use super::meta::{Api, receive_signed};
use super::*;
use axum::{Router, body::Bytes, http::HeaderMap, routing::post};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

pub(super) async fn webhook(pool: &PgPool, mut value: Value) {
    value["metadata"] = json!({"phone_number_id":"business-test"});
    let body = json!({"entry":[{"changes":[{"value":value}]}]}).to_string();
    let mut sig = Hmac::<Sha256>::new_from_slice(b"test-secret").unwrap();
    sig.update(body.as_bytes());
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-hub-signature-256",
        format!("sha256={}", hex::encode(sig.finalize().into_bytes()))
            .parse()
            .unwrap(),
    );
    receive_signed(
        pool,
        headers,
        Bytes::from(body),
        "test-secret",
        "business-test",
    )
    .await
    .unwrap();
}

fn meta(url: &str) -> Route {
    Route::Meta(Api::test(url, "confirmacao_plantao"))
}

#[test]
fn phone_normalization() {
    assert_eq!(phone("(11) 98765-4321").as_deref(), Some("5511987654321"));
    assert_eq!(phone("11 8765-4321").as_deref(), Some("551187654321"));
    assert_eq!(phone("55 11 98765-4321").as_deref(), Some("5511987654321"));
    assert_eq!(phone("+351 912 345 678").as_deref(), Some("351912345678"));
    assert_eq!(phone("(011) 8765-4321"), None);
    assert_eq!(phone("98765-4321"), None);
    assert_eq!(phone("11 98765-4321 ramal 2"), None);
}

#[sqlx::test]
async fn unreachable_provider_allows_retry(pool: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/messages", listener.local_addr().unwrap());
    drop(listener);
    let p: i32 = sqlx::query_scalar(
        "INSERT INTO professionals(name,phone) VALUES ('Teste','(11) 00000-0000') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let l: i32 = sqlx::query_scalar("INSERT INTO locations(name) VALUES ('Local') RETURNING id")
        .fetch_one(&pool)
        .await
        .unwrap();
    let id: i32 = sqlx::query_scalar("INSERT INTO shifts(professional_id,location_id,professional,location,starts_at,ends_at)
        VALUES ($1,$2,'Teste','Local',now()+interval '1 day',now()+interval '2 days') RETURNING id").bind(p).bind(l).fetch_one(&pool).await.unwrap();
    for _ in 0..2 {
        let input = SendRequest {
            version: 1,
            phone: "(11) 00000-0000".into(),
            authorized: true,
        };
        let error = dispatch(&pool, id, input, &meta(&url))
            .await
            .unwrap_err();
        assert_eq!(error.0, StatusCode::BAD_GATEWAY);
        let state: String =
            sqlx::query_scalar("SELECT state FROM shift_confirmations WHERE shift_id=$1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(state, "failed");
    }
}

#[sqlx::test]
async fn local_confirmation_flow(pool: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/messages", listener.local_addr().unwrap());
    let fake = Router::new().route("/messages",post(|Json(body): Json<Value>| async move {
        assert_eq!(body["to"], "5511000000000");
        assert_eq!(body["template"]["components"][0]["parameters"].as_array().unwrap().len(),2);
        let token = body["biz_opaque_callback_data"].as_str().unwrap();
        assert_eq!(body["template"]["components"][1]["parameters"][0]["payload"],format!("{token}:confirm"));
        Json(json!({"messages":[{"id":format!("wamid.{token}")}],"contacts":[{"wa_id":"5511000000000"}]}))
    }));
    let server = tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });
    let p: i32 = sqlx::query_scalar(
        "INSERT INTO professionals(name,phone) VALUES ('Teste','(11) 00000-0000') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let l: i32 =
        sqlx::query_scalar("INSERT INTO locations(name) VALUES ('Local de teste') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    for (answer, expected) in [("confirm", "confirmed"), ("decline", "declined")] {
        let id:i32=sqlx::query_scalar("INSERT INTO shifts(professional_id,location_id,professional,location,starts_at,ends_at)
            VALUES ($1,$2,'Teste','Teste',now()+interval '1 day',now()+interval '2 days') RETURNING id").bind(p).bind(l).fetch_one(&pool).await.unwrap();
        let input = || SendRequest {
            version: 1,
            phone: "(11) 00000-0000".into(),
            authorized: true,
        };
        let route = meta(&url);
        let send = || dispatch(&pool, id, input(), &route);
        assert_eq!(send().await.unwrap(), StatusCode::ACCEPTED);
        assert_eq!(send().await.unwrap_err().0, StatusCode::CONFLICT);
        let (token, message): (String, String) =
            sqlx::query_as("SELECT token,message_id FROM shift_confirmations WHERE shift_id=$1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let state = || {
            sqlx::query_scalar::<_, String>(
                "SELECT state FROM shift_confirmations WHERE shift_id=$1",
            )
            .bind(id)
            .fetch_one(&pool)
        };
        webhook(
            &pool,
            json!({"statuses":[{"status":"delivered","id":message}]}),
        )
        .await;
        assert_eq!(state().await.unwrap(), "delivered");
        let reply = |from: &str| json!({"messages":[{"type":"button","from":from,"button":{"payload":format!("{token}:{answer}")}}]});
        webhook(&pool, reply("wrong")).await;
        assert_eq!(state().await.unwrap(), "delivered");
        webhook(&pool, reply("5511000000000")).await;
        webhook(&pool, reply("5511000000000")).await;
        assert_eq!(state().await.unwrap(), expected);
        let queued: i64 = sqlx::query_scalar("SELECT count(*) FROM coverage_queue WHERE id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(queued, i64::from(answer == "decline"));
        sqlx::query("UPDATE shifts SET version=2 WHERE id=$1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE shift_confirmations SET state='sent' WHERE shift_id=$1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        webhook(&pool, reply("5511000000000")).await;
        assert_eq!(state().await.unwrap(), "sent");
    }
    assert_eq!(
        receive_signed(
            &pool,
            HeaderMap::new(),
            Bytes::new(),
            "test-secret",
            "business-test"
        )
        .await
        .unwrap_err()
        .0,
        StatusCode::FORBIDDEN
    );
    server.abort();
}
