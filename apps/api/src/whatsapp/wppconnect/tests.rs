use super::super::{Route, SendRequest, dispatch};
use super::*;
use axum::{Router, http::HeaderMap, routing::post};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn identifiers_and_answers() {
    let serialized = json!("true_5511999990000@c.us_3EB0AA11");
    assert_eq!(stanza(&serialized), Some("3EB0AA11"));
    assert_eq!(stanza(&json!({"_serialized":"false_1@lid_3EB0BB22","id":"3EB0BB22"})), Some("3EB0BB22"));
    assert_eq!(stanza(&json!("false_1@g.us_3EB0CC33_2@c.us")), Some("3EB0CC33"));
    assert_eq!(stanza(&json!("3EB0DD44")), Some("3EB0DD44"));
    assert_eq!(stanza(&Value::Null), None);
    assert_eq!(number(&json!("5511999990000@c.us")).as_deref(), Some("5511999990000"));
    assert_eq!(number(&json!({"_serialized":"5511999990000:3@c.us"})).as_deref(), Some("5511999990000"));
    assert_eq!(number(&json!("123456789012345@lid")), None);
    assert_eq!(number(&json!("120363000000000000@g.us")), None);
    for text in ["1", " Sim! ", "CONFIRMO", "confirmado."] {
        assert_eq!(answer(text), Some("confirmed"));
    }
    for text in ["2", "Não", "nao.", "Recuso"] {
        assert_eq!(answer(text), Some("declined"));
    }
    for text in ["", "12", "sim, mas chego atrasado", "ok", "talvez"] {
        assert_eq!(answer(text), None);
    }
    assert_eq!(variants("5551987654321"), ["5551987654321", "555187654321"]);
    assert_eq!(variants("555187654321"), ["555187654321", "5551987654321"]);
    assert_eq!(variants("551132654321"), ["551132654321", "5511932654321"]);
    assert_eq!(variants("351912345678"), ["351912345678"]);
    assert!(same(b"abc", b"abc"));
    assert!(!same(b"abc", b"abd"));
    assert!(!same(b"abc", b"abcd"));
}

fn event(kind: &str, mut fields: Value) -> Value {
    fields["event"] = json!(kind);
    fields["session"] = json!("homecare");
    fields
}

fn text(from: &str, body: &str) -> Value {
    event("onmessage", json!({"type":"chat","from":from,"body":body,"fromMe":false,"isGroupMsg":false}))
}

#[sqlx::test]
async fn text_confirmation_flow(pool: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = Gateway::test(&format!("http://{}", listener.local_addr().unwrap()));
    let outcome = Arc::new(AtomicUsize::new(201));
    let (sent, status) = (Arc::new(AtomicUsize::new(0)), outcome.clone());
    let fake = Router::new()
        .route("/api/homecare/send-message", post(move |headers: HeaderMap, Json(body): Json<Value>| async move {
            assert_eq!(headers["authorization"], "Bearer test-token");
            assert_eq!(body["phone"], "5511000000000");
            assert_eq!(body["isGroup"], false);
            let message = body["message"].as_str().unwrap();
            assert!(message.contains("Responda *1* para confirmar ou *2* para recusar"));
            let code = StatusCode::from_u16(status.load(Ordering::SeqCst) as u16).unwrap();
            let n = sent.fetch_add(1, Ordering::SeqCst);
            // WhatsApp answers with its own form of the number, here without the ninth digit.
            (code, Json(json!({"status":"success","response":[
                {"id":format!("true_551100000000@c.us_3EB0{n}"),"to":"551100000000@c.us"}]})))
        }))
        .route("/api/homecare/contact/pn-lid/{lid}", axum::routing::get(|| async {
            Json(json!({"lid":{"_serialized":"777@lid"},"phoneNumber":{"_serialized":"551100000000@c.us"}}))
        }));
    let server = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let pool = &pool;
    let route = &Route::Wppconnect(gateway);
    let Route::Wppconnect(gateway) = route else { unreachable!() };
    sqlx::raw_sql(
        "INSERT INTO professionals(name,phone) VALUES ('Teste','(11) 00000-0000');
         INSERT INTO locations(name) VALUES ('Local');",
    )
    .execute(pool)
    .await
    .unwrap();
    let shift = || async move {
        sqlx::query_scalar::<_, i32>("INSERT INTO shifts(professional_id,location_id,professional,location,starts_at,ends_at)
            VALUES (1,1,'Teste','Local',now()+interval '1 day',now()+interval '2 days') RETURNING id")
            .fetch_one(pool).await.unwrap()
    };
    let request = |id| {
        let input = SendRequest { version: 1, phone: "(11) 00000-0000".into(), authorized: true };
        dispatch(pool, id, input, route)
    };
    let row = |id: i32| async move {
        sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
            "SELECT state,message_id,wa_id FROM shift_confirmations WHERE shift_id=$1")
            .bind(id).fetch_one(pool).await.unwrap()
    };
    let state = |id: i32| async move { row(id).await.0 };
    let feed = |event: Value| async move { apply(pool, gateway, &event).await.unwrap() };

    // A closed session is a definite failure that may be retried. A failed send is not.
    let first = shift().await;
    outcome.store(404, Ordering::SeqCst);
    assert_eq!(request(first).await.unwrap_err().0, StatusCode::BAD_GATEWAY);
    assert_eq!(state(first).await, "failed");
    outcome.store(201, Ordering::SeqCst);
    assert_eq!(request(first).await.unwrap(), StatusCode::ACCEPTED);
    assert_eq!(request(first).await.unwrap_err().0, StatusCode::CONFLICT);
    let (sent_state, message, wa_id) = row(first).await;
    assert_eq!((sent_state.as_str(), wa_id.as_deref()), ("sent", Some("551100000000")));
    let message = message.unwrap();
    assert!(!message.contains('_'));

    // Delivery receipts match on the stanza, whichever chat form they carry.
    feed(event("onack", json!({"ack":0,"id":{"_serialized":format!("true_777@lid_{message}"),"id":message}}))).await;
    assert_eq!(state(first).await, "sent");
    feed(event("onack", json!({"ack":3,"id":{"_serialized":format!("true_777@lid_{message}"),"id":message}}))).await;
    assert_eq!(state(first).await, "delivered");
    feed(event("onack", json!({"ack":-1,"id":format!("true_551100000000@c.us_{message}")}))).await;
    assert_eq!(state(first).await, "delivered");

    // Only the recipient, in a private text, answers. Other sessions are ignored.
    feed(text("5511999999999@c.us", "1")).await;
    feed(text("551100000000@c.us", "pode ser")).await;
    let mut other = text("551100000000@c.us", "1");
    other["session"] = json!("outra");
    feed(other).await;
    let mut group = text("551100000000@c.us", "1");
    group["isGroupMsg"] = json!(true);
    feed(group).await;
    assert_eq!(state(first).await, "delivered");
    feed(text("777@lid", " Sim! ")).await;
    assert_eq!(state(first).await, "confirmed");
    feed(text("551100000000@c.us", "2")).await;
    assert_eq!(state(first).await, "confirmed");

    // With two open requests a bare answer is ambiguous. A quoted one names its shift.
    let (second, third) = (shift().await, shift().await);
    request(second).await.unwrap();
    request(third).await.unwrap();
    feed(text("551100000000@c.us", "2")).await;
    assert_eq!((state(second).await, state(third).await), ("sent".into(), "sent".into()));
    let quote = |id: String, body: &str| {
        let mut reply = text("777@lid", body);
        reply["quotedMsgId"] = json!(format!("true_777@lid_{id}"));
        reply
    };
    feed(quote("3EB0unknown".into(), "2")).await;
    assert_eq!((state(second).await, state(third).await), ("sent".into(), "sent".into()));
    feed(quote(row(third).await.1.unwrap(), "Não.")).await;
    assert_eq!((state(second).await, state(third).await), ("sent".into(), "declined".into()));
    let queued: i64 = sqlx::query_scalar("SELECT count(*) FROM coverage_queue WHERE id=$1")
        .bind(third).fetch_one(pool).await.unwrap();
    assert_eq!(queued, 1);

    // An edited shift is a new version. Answers to the old request no longer count.
    sqlx::query("UPDATE shifts SET version=2 WHERE id=$1").bind(second).execute(pool).await.unwrap();
    feed(quote(row(second).await.1.unwrap(), "1")).await;
    feed(text("551100000000@c.us", "1")).await;
    assert_eq!(state(second).await, "sent");

    // An error from the send itself may have left the phone. Keep it pending.
    let fourth = shift().await;
    outcome.store(500, Ordering::SeqCst);
    assert_eq!(request(fourth).await.unwrap_err().0, StatusCode::BAD_GATEWAY);
    assert_eq!(state(fourth).await, "pending");
    server.abort();
}

#[test]
fn session_state_for_the_panel() {
    let state = |value: Value| read_state(Some(&value));
    assert_eq!(state(json!({"status":null,"qrcode":null})).0, "CLOSED");
    let pairing = state(json!({"status":"QRCODE","qrcode":"data:image/png;base64,AAAA"}));
    assert_eq!(pairing.1.as_deref(), Some("data:image/png;base64,AAAA"));
    assert_eq!(state(json!({"status":"QRCODE","qrcode":"javascript:alert(1)"})).1, None);
    let connected = state(json!({"status":"CONNECTED","qrcode":"data:image/png;base64,AAAA"}));
    assert_eq!(connected, ("CONNECTED".to_owned(), None));
    assert_eq!(read_state(None).0, "OFFLINE");
}
