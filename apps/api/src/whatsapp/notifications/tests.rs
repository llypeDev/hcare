use super::super::tests::webhook;
use super::*;
use axum::{Router, routing::post};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

async fn setup(pool: &PgPool) -> Channel {
    sqlx::raw_sql(
        "INSERT INTO users(login,name,password_hash,role) VALUES ('coord','Coordenação','test','coordenacao');
         INSERT INTO professionals(name,phone) VALUES ('Nome privado','11999999999');
         INSERT INTO locations(name,address) VALUES ('Residência privada','Endereço privado');
         INSERT INTO shifts(professional_id,location_id,professional,location,starts_at,ends_at)
         VALUES (1,1,'Ana','Casa',now()-interval '15 minutes',now()+interval '2 hours');"
    ).execute(pool).await.unwrap();
    Channel {
        route: meta("http://127.0.0.1:0"),
        provider: Provider::Meta,
        recipient: "5511000000000".into(),
        template: Some("alerta_ponto".into()),
        key: "test-key".into(),
    }
}

fn meta(url: &str) -> Route {
    Route::Meta {
        url: url.into(),
        access: "test".into(),
        template: "alerta_ponto".into(),
    }
}

fn change(enabled: bool, revision: i32) -> Change {
    Change {
        enabled,
        revision,
        key: Some("test-key".into()),
        authorized: enabled,
    }
}

async fn activate(pool: &PgPool, c: &Channel) {
    assert!(reserve(pool, c).await.unwrap().is_none());
    change_channel(pool, Some(c), 1, change(true, 0))
        .await
        .unwrap();
    // Activation is not retroactive.
    assert!(reserve(pool, c).await.unwrap().is_none());
    sqlx::query("UPDATE whatsapp_alert_channel SET enabled_at=now()-interval '1 hour'")
        .execute(pool)
        .await
        .unwrap();
}

async fn state(pool: &PgPool) -> String {
    sqlx::query_scalar("SELECT state FROM whatsapp_alert_status ORDER BY id DESC LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test]
async fn coordination_notifications(pool: PgPool) {
    let mut c = setup(&pool).await;
    assert_eq!(
        change_channel(
            &pool,
            Some(&c),
            1,
            Change {
                authorized: false,
                ..change(true, 0)
            }
        )
        .await
        .unwrap_err()
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        change_channel(
            &pool,
            Some(&c),
            1,
            Change {
                key: Some("wrong".into()),
                ..change(true, 0)
            }
        )
        .await
        .unwrap_err()
        .0,
        StatusCode::PRECONDITION_FAILED
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    c.route = meta(&format!("http://{}/messages", listener.local_addr().unwrap()));
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let fake = Router::new().route(
        "/messages",
        post(move |Json(body): Json<Value>| async move {
            assert_eq!(body["to"], "5511000000000");
            assert_eq!(body["template"]["name"], "alerta_ponto");
            let components = body["template"]["components"].as_array().unwrap();
            assert_eq!(components.len(), 1);
            let params = components[0]["parameters"].as_array().unwrap();
            assert_eq!(params.len(), 3);
            assert_eq!(params[0]["text"], "1");
            assert_eq!(params[2]["text"], "Entrada pendente");
            assert!(!body.to_string().contains("privad"));
            assert!(
                body["biz_opaque_callback_data"]
                    .as_str()
                    .unwrap()
                    .starts_with("alert-")
            );
            calls.fetch_add(1, Ordering::SeqCst);
            Json(json!({"messages":[{"id":"wamid.alert"}]}))
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let client = client().unwrap();
    activate(&pool, &c).await;
    let (one, two) = tokio::join!(
        deliver_one(&pool, &client, &c),
        deliver_one(&pool, &client, &c)
    );
    assert_ne!(one.unwrap(), two.unwrap());
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(state(&pool).await, "sent");
    assert!(!deliver_one(&pool, &client, &c).await.unwrap());
    for status in ["delivered", "read", "sent", "failed"] {
        webhook(
            &pool,
            json!({"statuses":[{"id":"wamid.alert","status":status}]}),
        )
        .await;
        assert_eq!(state(&pool).await, "delivered");
    }
    let Json(info) = status(State(pool.clone())).await.unwrap();
    assert_eq!(info.history.len(), 1);
    assert_eq!(info.history[0].suffix, "0000");
    // A new stage may notify, but a review between reservation and HTTP cancels it.
    sqlx::query("UPDATE shifts SET starts_at=now()-interval '62 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let next = reserve(&pool, &c).await.unwrap().unwrap();
    assert_eq!(next.kind, "possible");
    sqlx::query(
        "INSERT INTO attendance_reviews(shift_id,version,kind,entry_id,reviewed_by,note,absence)
                 VALUES (1,1,'possible',0,1,'Conferido',false)",
    )
    .execute(&pool)
    .await
    .unwrap();
    deliver(&pool, &client, &c, next).await.unwrap();
    assert_eq!(state(&pool).await, "cancelled");
    sqlx::query("UPDATE shifts SET ends_at=now()-interval '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    let next = reserve(&pool, &c).await.unwrap().unwrap();
    assert_eq!(next.kind, "missing");
    sqlx::query(
        "INSERT INTO attendance_reviews(shift_id,version,kind,entry_id,reviewed_by,note,absence)
         VALUES (1,1,'missing',0,1,'Nota que não deve ser enviada',true)",
    )
    .execute(&pool)
    .await
    .unwrap();
    deliver(&pool, &client, &c, next).await.unwrap();
    assert_eq!(state(&pool).await, "cancelled");
    let next = reserve(&pool, &c).await.unwrap().unwrap();
    assert_eq!(next.kind, "confirmed");
    let payload = content(&next).text();
    assert!(payload.contains("Falta confirmada"));
    assert!(!payload.contains("Nota que"));
    change_channel(&pool, Some(&c), 1, change(false, 1))
        .await
        .unwrap();
    deliver(&pool, &client, &c, next).await.unwrap();
    assert_eq!(state(&pool).await, "cancelled");
    assert_eq!(count.load(Ordering::SeqCst), 1);
    server.abort();
}

#[sqlx::test]
async fn recoverable_and_ambiguous_delivery(pool: PgPool) {
    let mut c = setup(&pool).await;
    activate(&pool, &c).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    c.route = meta(&format!("http://{}/messages", listener.local_addr().unwrap()));
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let fake = Router::new().route(
        "/messages",
        post(move || async move {
            match calls.fetch_add(1, Ordering::SeqCst) {
                0 => StatusCode::TOO_MANY_REQUESTS,
                _ => StatusCode::BAD_GATEWAY,
            }
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let client = client().unwrap();
    assert!(deliver_one(&pool, &client, &c).await.unwrap());
    assert_eq!(state(&pool).await, "failed");
    assert!(!deliver_one(&pool, &client, &c).await.unwrap());
    sqlx::query("UPDATE whatsapp_alert_attempts SET retry_at=now()-interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(deliver_one(&pool, &client, &c).await.unwrap());
    assert_eq!(state(&pool).await, "unknown");
    assert!(!deliver_one(&pool, &client, &c).await.unwrap());
    let token: String =
        sqlx::query_scalar("SELECT token FROM whatsapp_alert_attempts WHERE attempt=2")
            .fetch_one(&pool)
            .await
            .unwrap();
    webhook(&pool,json!({"statuses":[{"id":"wamid.2","status":"delivered","biz_opaque_callback_data":token}]})).await;
    assert_eq!(state(&pool).await, "delivered");
    assert_eq!(count.load(Ordering::SeqCst), 2);
    server.abort();
}
