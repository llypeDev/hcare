use super::*;
use axum::{Router, routing::{get, post}};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn only_live_locations_count() {
    let live = |fields: Value| matches!(place(&fields), Some(Place::Live(lat, lng)) if (lat, lng) == (-30.0346, -51.2177));
    assert!(live(json!({"type":"location","isLive":true,"lat":-30.0346,"lng":"-51.2177"})));
    assert!(live(json!({"type":"live_location","lat":-30.0346,"lng":-51.2177})));
    // "Current location" lets the sender drag the pin, so it is the same as any place.
    assert!(matches!(place(&json!({"type":"location","lat":-30.0346,"lng":-51.2177})), Some(Place::Pinned)));
    assert!(matches!(place(&json!({"type":"location","isLive":false,"lat":-30.0,"lng":-51.0})), Some(Place::Pinned)));
    assert!(matches!(place(&json!({"type":"live_location"})), Some(Place::Unfixed)));
    assert!(matches!(place(&json!({"type":"live_location","lat":-95.0,"lng":10.0})), Some(Place::Unfixed)));
    for body in ["https://maps.google.com/?q=-30.0346,-51.2177", "cheguei"] {
        assert!(place(&json!({"type":"chat","body":body})).is_none());
    }
    assert!(leaving(&json!({"body":" Saída. "})));
    assert!(leaving(&json!({"body":"SAIDA"})));
    assert!(!leaving(&json!({"body":"saída às 19h?"})));
}

fn jpeg(side: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let pixels = image::RgbImage::from_pixel(side, side, image::Rgb([40, 120, 90]));
    JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(&pixels).unwrap();
    bytes
}

#[test]
fn photos_are_bounded_and_reencoded() {
    let small = compact_photo(jpeg(64)).unwrap();
    assert_eq!(image::load_from_memory(&small).unwrap().width(), 64);
    let large = compact_photo(jpeg(2000)).unwrap();
    assert_eq!(image::load_from_memory(&large).unwrap().width(), 1280);
    assert!(compact_photo(b"not an image".to_vec()).is_none());
}

fn message(kind: &str, from: &str, mut fields: Value) -> Value {
    fields["type"] = json!(kind);
    fields["from"] = json!(from);
    fields["id"] = json!(format!("false_{from}_3EB0MEDIA"));
    fields
}

#[sqlx::test]
async fn photo_and_location_confirm_presence(pool: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = Gateway::test(&format!("http://{}", listener.local_addr().unwrap()));
    let texts = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let (log, count) = (texts.clone(), Arc::new(AtomicUsize::new(0)));
    let fake = Router::new()
        .route("/api/homecare/send-message", post(move |Json(body): Json<Value>| async move {
            log.lock().unwrap().push(body["message"].as_str().unwrap().to_owned());
            let n = count.fetch_add(1, Ordering::SeqCst);
            let phone = body["phone"].as_str().unwrap();
            (StatusCode::CREATED, Json(json!({"response":[{"id":format!("true_{phone}@c.us_3EB0P{n}"),"to":format!("{phone}@c.us")}]})))
        }))
        .route("/api/homecare/get-media-by-message/{id}", get(|Path(id): Path<String>| async move {
            assert_eq!(id, "false_5511000000001@c.us_3EB0MEDIA");
            Json(json!({"mimetype":"image/jpeg","base64":STANDARD.encode(jpeg(1600))}))
        }));
    let server = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let client = client().unwrap();
    sqlx::raw_sql(
        "INSERT INTO users(login,name,password_hash,role) VALUES ('coord','Coordenação','x','coordenacao');
         INSERT INTO professionals(name,phone) VALUES ('Ana','(11) 00000-0001'),('Bruno','(11) 00000-0002'),('Caio',NULL);
         INSERT INTO locations(name,latitude,longitude,radius_m) VALUES ('Casa',-30.0346,-51.2177,150);
         INSERT INTO shifts(professional_id,location_id,professional,location,starts_at,ends_at) VALUES
           (1,1,'Ana','Casa',now()-interval '5 minutes',now()+interval '6 hours'),
           (2,1,'Bruno','Casa',now()-interval '5 minutes',now()+interval '6 hours'),
           (3,1,'Caio','Casa',now()-interval '5 minutes',now()+interval '6 hours');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let pool = &pool;
    let gateway = &gateway;
    let feed = |event: Value| async move { incoming(pool, gateway, &event).await.unwrap() };
    let state = |shift: i32| async move {
        sqlx::query_as::<_, (Option<String>, Option<i32>, Option<i32>, bool)>(
            "SELECT outcome,distance_m,period_id,photo IS NOT NULL FROM presence_requests WHERE shift_id=$1 ORDER BY id DESC LIMIT 1")
            .bind(shift).fetch_one(pool).await.unwrap()
    };
    let last = || texts.lock().unwrap().last().cloned().unwrap();

    // The server asks only after an activation, once per shift, and never without a phone.
    assert!(due(pool).await.unwrap().is_empty());
    sqlx::query("UPDATE presence_settings SET auto_enabled_at=now()-interval '1 hour'").execute(pool).await.unwrap();
    assert_eq!(due(pool).await.unwrap(), [(1, 1), (2, 1)]);
    assert!(matches!(send_request(pool, gateway, &client, 1, 1, None).await.unwrap(), Some(Sent::Accepted)));
    assert!(send_request(pool, gateway, &client, 1, 1, None).await.unwrap().is_none());
    assert!(send_request(pool, gateway, &client, 3, 1, Some(1)).await.unwrap().is_none());
    assert_eq!(due(pool).await.unwrap(), [(2, 1)]);
    assert!(last().contains("localização em tempo real"));

    // Other messages stay with the confirmation flow. Strangers' media is dropped.
    assert!(!feed(message("chat", "5511000000001@c.us", json!({"body":"1"}))).await);
    assert!(feed(message("image", "5511999999999@c.us", json!({}))).await);
    assert_eq!(state(1).await, (None, None, None, false));

    // Inside the radius the entry is recorded when the second piece arrives.
    assert!(feed(message("image", "5511000000001@c.us", json!({}))).await);
    assert_eq!(state(1).await, (None, None, None, true));
    assert!(last().contains("envie sua *localização em tempo real*"));
    // A pin next to the site is refused and told why. So is a typed link.
    assert!(feed(message("location", "5511000000001@c.us", json!({"lat":-30.0346,"lng":-51.2177}))).await);
    assert!(last().contains("localização fixa não é aceita"));
    assert!(!feed(message("chat", "5511000000001@c.us", json!({"body":"https://maps.google.com/?q=-30.0346,-51.2177"}))).await);
    assert_eq!(state(1).await, (None, None, None, true));
    // The live share counts, whether as the message itself or as one of its updates.
    let mut update = message("live_location", "5511000000001@c.us", json!({"lat":-30.0350,"lng":-51.2177,"update":true}));
    update["id"] = Value::Null;
    assert!(feed(update.clone()).await);
    let (outcome, metres, period, _) = state(1).await;
    assert_eq!(outcome.as_deref(), Some("confirmed"));
    assert!((40..=50).contains(&metres.unwrap()));
    assert!(last().contains("Presença confirmada"));
    let sent = texts.lock().unwrap().len();
    assert!(feed(update).await);
    assert_eq!(texts.lock().unwrap().len(), sent);
    let (recorder, open): (Option<i32>, bool) =
        sqlx::query_as("SELECT recorded_by,exited_at IS NULL FROM work_periods WHERE id=$1")
            .bind(period.unwrap()).fetch_one(pool).await.unwrap();
    assert_eq!((recorder, open), (None, true));
    let stored: Vec<u8> = sqlx::query_scalar("SELECT photo FROM presence_requests WHERE shift_id=1")
        .fetch_one(pool).await.unwrap();
    assert_eq!(image::load_from_memory(&stored).unwrap().width(), 1280);
    // The day listing still shows a period nobody's login recorded.
    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date")
        .fetch_one(pool).await.unwrap();
    let periods: Value = sqlx::query_scalar(&format!(
        "SELECT periods FROM ({}) t WHERE id=1", include_str!("../../time_list.sql").trim_end().trim_end_matches(';')))
        .bind(today).bind(None::<i32>).bind(true)
        .fetch_one(pool).await.unwrap();
    assert_eq!(periods[0]["recorded_by"], "WhatsApp");

    // The exit word closes that period, once.
    assert!(feed(message("chat", "5511000000001@c.us", json!({"body":"Saída"}))).await);
    sqlx::query("UPDATE work_periods SET entered_at=entered_at-interval '1 minute'").execute(pool).await.unwrap();
    assert!(feed(message("chat", "5511000000001@c.us", json!({"body":"Saída"}))).await);
    assert!(last().contains("Saída registrada"));
    let sent = texts.lock().unwrap().len();
    assert!(feed(message("chat", "5511000000001@c.us", json!({"body":"saida"}))).await);
    assert_eq!(texts.lock().unwrap().len(), sent);

    // Outside the radius coordination decides, and the entry keeps the evidence time.
    send_request(pool, gateway, &client, 2, 1, Some(1)).await.unwrap();
    // WhatsApp may report the sender without the ninth digit and no stored ID to match.
    sqlx::query("UPDATE presence_requests SET recipient='5511900000002',wa_id=NULL WHERE shift_id=2").execute(pool).await.unwrap();
    assert!(feed(message("location", "551100000002@c.us", json!({"isLive":true,"lat":-30.10,"lng":-51.30}))).await);
    sqlx::query("UPDATE presence_requests SET photo=$1,photo_at=now() WHERE shift_id=2")
        .bind(jpeg(8)).execute(pool).await.unwrap();
    let request: i32 = sqlx::query_scalar("SELECT id FROM presence_requests WHERE shift_id=2").fetch_one(pool).await.unwrap();
    assert!(evaluate(pool, request).await.unwrap().contains("coordenação vai conferir"));
    let (outcome, metres, period, _) = state(2).await;
    assert_eq!((outcome.as_deref(), period), (Some("review"), None));
    assert!(metres.unwrap() > 5000);
    assert_eq!(settle(pool, request, 1, true, " ").await.unwrap_err().0, INVALID);
    assert_eq!(settle(pool, request, 1, true, "Visita ao hospital").await.unwrap(), StatusCode::NO_CONTENT);
    assert_eq!(settle(pool, request, 1, false, "De novo").await.unwrap_err().0, StatusCode::PRECONDITION_FAILED);
    let (outcome, _, period, _) = state(2).await;
    assert_eq!(outcome.as_deref(), Some("confirmed"));
    let matches: bool = sqlx::query_scalar(
        "SELECT w.entered_at=date_trunc('second',greatest(r.photo_at,r.located_at))
         FROM work_periods w JOIN presence_requests r ON r.period_id=w.id WHERE w.id=$1")
        .bind(period.unwrap()).fetch_one(pool).await.unwrap();
    assert!(matches);
    assert!(due(pool).await.unwrap().is_empty());
    server.abort();
}
