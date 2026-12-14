use super::*;

async fn seed(pool: &PgPool) -> (String, String) {
    auth::test_user(pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(pool, "dp", "dp", "senha-de-teste-2").await;
    let coord = session(&sign_in(pool, "coord", "senha-de-teste-1").await);
    let dp = session(&sign_in(pool, "dp", "senha-de-teste-2").await);
    sqlx::raw_sql(
        "INSERT INTO professionals(name) VALUES ('Ana'),('Bruno');
        INSERT INTO locations(name) VALUES ('Casa');
        INSERT INTO shifts(professional_id,location_id,professional,location,starts_at,ends_at)
        VALUES (1,1,'Ana','Casa','2025-01-31 19:00-03','2025-02-01 07:00-03'),
               (1,1,'Ana','Casa',now()-interval '2 hours',now()+interval '4 hours'),
               (2,1,'Bruno','Casa',now()-interval '2 hours',now()+interval '4 hours'),
               (1,1,'Ana','Casa','2025-02-14 19:00-03','2025-02-15 07:00-03');",
    )
    .execute(pool)
    .await
    .unwrap();
    (coord, dp)
}

#[sqlx::test]
async fn split_night_and_payroll(pool: PgPool) {
    let (coord, dp) = seed(&pool).await;
    let first = json!({"version":1,"professional_id":1,"reason":"Conferência",
        "entered_at":"2025-01-31T19:00","exited_at":"2025-02-01T01:00"});
    let next = json!({"version":1,"professional_id":2,"reason":"Substituição",
        "entered_at":"2025-02-01T01:00","exited_at":"2025-02-01T07:00"});
    let manual = |v| call(&pool, "POST", "/api/time/1/manual", &coord, Some(v));
    assert_eq!(
        call(
            &pool,
            "POST",
            "/api/time/1/manual",
            &dp,
            Some(first.clone())
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    let mut invalid = first.clone();
    invalid["reason"] = " ".into();
    assert_eq!(
        manual(invalid).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(manual(first.clone()).await.status(), StatusCode::CREATED);
    assert_eq!(manual(first.clone()).await.status(), StatusCode::CONFLICT);
    assert_eq!(manual(next).await.status(), StatusCode::CREATED);
    let day = || call(&pool, "GET", "/api/time?day=2025-02-01", &dp, None);
    let rows = body(day().await).await;
    assert_eq!(rows[0]["professional"], "Ana");
    assert_eq!(rows[0]["periods"][0]["seconds"], 21600);
    assert_eq!(rows[0]["periods"][1]["seconds"], 21600);
    assert_eq!(rows[0]["periods"][1]["professional"], "Bruno");
    let jan = || call(&pool, "GET", "/api/payroll?month=2025-01", &dp, None);
    let feb = || call(&pool, "GET", "/api/payroll?month=2025-02", &dp, None);
    assert_eq!(body(jan().await).await[0]["worked"], 18000);
    let lines = body(feb().await).await;
    assert_eq!(lines[0]["planned"], 25200);
    assert_eq!(lines[0]["worked"], 3600);
    assert_eq!(lines[0]["gap"], 0);
    assert_eq!(lines[1]["gap"], 43200);
    assert_eq!(lines[2]["planned"], 0);
    assert_eq!(lines[2]["worked"], 21600);
    assert_eq!(
        call(&pool, "DELETE", "/api/shifts/1?version=1", &coord, None)
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let edit = json!({"version":1,"professional_id":2,"location_id":1,"starts_at":"2025-01-31T19:00","ends_at":"2025-02-01T07:00"});
    assert_eq!(
        call(&pool, "PUT", "/api/shifts/1", &coord, Some(edit))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let cancel = || {
        call(
            &pool,
            "POST",
            "/api/time/periods/1/void",
            &coord,
            Some(json!({"reason":"Faltou o intervalo"})),
        )
    };
    assert_eq!(cancel().await.status(), StatusCode::NO_CONTENT);
    assert_eq!(cancel().await.status(), StatusCode::PRECONDITION_FAILED);
    assert_eq!(body(jan().await).await[0]["worked"], 0);
    assert_eq!(body(feb().await).await[0]["gap"], 3600);
    let mut corrected = first;
    corrected["paused_at"] = "2025-01-31T23:45".into();
    corrected["resumed_at"] = "2025-02-01T00:15".into();
    assert_eq!(manual(corrected).await.status(), StatusCode::CREATED);
    let lines = body(jan().await).await;
    assert_eq!(lines[0]["paused"], 900);
    assert_eq!(lines[0]["gap"], 0);
    assert_eq!(lines[0]["worked"], 17100);
    assert_eq!(body(feb().await).await[0]["worked"], 2700);
    assert_eq!(
        body(day().await).await[0]["periods"][0]["void_reason"],
        "Faltou o intervalo"
    );
}

#[sqlx::test]
async fn own_punches_only(pool: PgPool) {
    let (coord, dp) = seed(&pool).await;
    let worker = json!({"name":"Ana","login":"ana","role":"profissional","professional_id":1,"password":"senha-de-teste-3"});
    let create = |value| call(&pool, "POST", "/api/users", &coord, Some(value));
    assert_eq!(create(worker.clone()).await.status(), StatusCode::CREATED);
    let mut duplicate = worker;
    duplicate["login"] = "ana2".into();
    assert_eq!(create(duplicate).await.status(), StatusCode::CONFLICT);
    let ana = session(&sign_in(&pool, "ana", "senha-de-teste-3").await);
    for path in [
        "/api/shifts/today",
        "/api/coverage",
        "/api/catalog/professionals",
        "/api/payroll?month=2025-01",
        "/api/users",
    ] {
        assert_eq!(
            call(&pool, "GET", path, &ana, None).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    let date: String =
        sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'America/Sao_Paulo','YYYY-MM-DD')")
            .fetch_one(&pool)
            .await
            .unwrap();
    let url = format!("/api/time?day={date}");
    let list = || call(&pool, "GET", &url, &ana, None);
    assert_eq!(body(list().await).await.as_array().unwrap().len(), 1);
    let entry = || Some(json!({"version":1,"action":"enter"}));
    let path = "/api/time/2/punch";
    assert_eq!(
        call(&pool, "POST", path, &dp, entry()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&pool, "POST", "/api/time/3/punch", &ana, entry())
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let enter = || call(&pool, "POST", path, &ana, entry());
    let (one, two) = tokio::join!(enter(), enter());
    let mut codes = [one.status(), two.status()];
    codes.sort();
    assert_eq!(codes, [StatusCode::NO_CONTENT, StatusCode::CONFLICT]);
    let row = body(list().await).await;
    let id = &row[0]["periods"][0]["id"];
    assert!(row[0]["periods"][0]["seconds"].is_null());
    let month = format!("/api/payroll?month={}", &date[..7]);
    let lines = body(call(&pool, "GET", &month, &dp, None).await).await;
    let current = lines
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["shift_id"] == 2)
        .unwrap();
    assert_eq!(current["worked"], 0);
    assert_eq!(current["pending"], 1);
    let act = |action: &str| {
        call(
            &pool,
            "POST",
            path,
            &ana,
            Some(json!({"version":1,"action":action,"period_id":id})),
        )
    };
    assert_eq!(
        act("resume").await.status(),
        StatusCode::PRECONDITION_FAILED
    );
    // Advance fixture timestamps without sleeping between server-side punches.
    for action in ["pause", "resume", "exit"] {
        sqlx::query(
            "UPDATE work_periods SET entered_at=entered_at-interval '1 minute',
            paused_at=paused_at-interval '1 minute',resumed_at=resumed_at-interval '1 minute'",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(act(action).await.status(), StatusCode::NO_CONTENT);
        if action == "pause" {
            assert_eq!(act("exit").await.status(), StatusCode::PRECONDITION_FAILED);
        }
    }
    assert_eq!(enter().await.status(), StatusCode::PRECONDITION_FAILED);
    let row = body(list().await).await;
    let seconds = row[0]["periods"][0]["seconds"].as_i64().unwrap();
    assert!(seconds >= 120);
    assert!(row[0]["periods"][0]["manual_reason"].is_null());
}

#[sqlx::test]
async fn punches_with_optional_location(pool: PgPool) {
    let (coord, dp) = seed(&pool).await;
    for (name, person) in [("ana", 1), ("bruno", 2)] {
        let new = json!({"name":name,"login":name,"role":"profissional","professional_id":person,"password":"senha-de-teste-3"});
        assert_eq!(
            call(&pool, "POST", "/api/users", &coord, Some(new))
                .await
                .status(),
            StatusCode::CREATED
        );
    }
    let ana = session(&sign_in(&pool, "ana", "senha-de-teste-3").await);
    let bruno = session(&sign_in(&pool, "bruno", "senha-de-teste-3").await);
    let site = |v| call(&pool, "PUT", "/api/catalog/locations/1", &coord, Some(v));
    assert_eq!(
        site(json!({"name":"Casa","latitude":91,"longitude":20,"radius_m":10}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        site(json!({"name":"Casa","late_minutes":10,"absence_minutes":9}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let settings = json!({"name":"Casa","latitude":-23.55,"longitude":-46.63,"radius_m":150,"late_minutes":12,"absence_minutes":65});
    assert_eq!(site(settings.clone()).await.status(), StatusCode::OK);
    let places = body(call(&pool, "GET", "/api/catalog/locations", &dp, None).await).await;
    assert!(places[0].get("latitude").is_none());
    assert_eq!(places[0]["late_minutes"], 12);
    let day: String =
        sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'America/Sao_Paulo','YYYY-MM-DD')")
            .fetch_one(&pool)
            .await
            .unwrap();
    let url = format!("/api/time?day={day}");
    let list = || call(&pool, "GET", &url, &ana, None);
    let mark = |v| call(&pool, "POST", "/api/time/2/punch", &ana, Some(v));
    assert_eq!(
        mark(json!({"version":1,"action":"enter"})).await.status(),
        StatusCode::NO_CONTENT
    );
    let data = body(list().await).await;
    let p = &data[0]["periods"][0];
    let check = &p["checks"][0];
    assert_eq!(check["state"], "pending");
    let path = format!("/api/time/checks/{}", check["id"]);
    let sample =
        || Some(json!({"status":"located","latitude":-23.55,"longitude":-46.63,"accuracy":4.3}));
    assert_eq!(
        call(&pool, "POST", &path, &dp, sample()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&pool, "POST", &path, &bruno, sample()).await.status(),
        StatusCode::PRECONDITION_FAILED
    );
    assert_eq!(
        call(&pool, "POST", &path, &ana, sample()).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&pool, "POST", &path, &ana, sample()).await.status(),
        StatusCode::PRECONDITION_FAILED
    );
    let result = body(list().await).await;
    let geo = &result[0]["periods"][0]["checks"][0];
    assert_eq!(geo["state"], "inside");
    assert_eq!(geo["accuracy_m"], 5);
    assert!(geo.get("latitude").is_none());
    let dp_list = body(call(&pool, "GET", &url, &dp, None).await).await;
    assert_eq!(dp_list[0]["periods"][0]["checks"], json!([]));
    sqlx::query("UPDATE work_periods SET entered_at=entered_at-interval '2 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        mark(json!({"version":1,"action":"exit","period_id":p["id"]}))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    let result = body(list().await).await;
    let check = &result[0]["periods"][0]["checks"][1];
    assert_eq!(check["action"], "exit");
    let path = format!("/api/time/checks/{}", check["id"]);
    let mut updated = settings;
    updated["radius_m"] = 200.into();
    assert_eq!(site(updated).await.status(), StatusCode::OK);
    assert_eq!(
        call(&pool, "POST", &path, &ana, sample()).await.status(),
        StatusCode::PRECONDITION_FAILED
    );
    let result = body(list().await).await;
    assert_eq!(result[0]["periods"][0]["checks"][1]["state"], "changed");
    assert!(result[0]["periods"][0]["seconds"].as_i64().unwrap() >= 120);
}

#[sqlx::test]
async fn alert_stages_and_review(pool: PgPool) {
    let (coord, dp) = seed(&pool).await;
    let day: String =
        sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'America/Sao_Paulo','YYYY-MM-DD')")
            .fetch_one(&pool)
            .await
            .unwrap();
    let url = format!("/api/time/alerts?day={day}");
    let list = || call(&pool, "GET", &url, &dp, None);
    let states = body(list().await).await;
    assert_eq!(states[0]["kind"], "possible");
    let assess = |kind: &str, absence: bool| {
        Some(json!({"kind":kind,"version":1,"entry_id":0,"absence":absence,"note":"Conferido"}))
    };
    let path = "/api/time/alerts/2/review";
    assert_eq!(
        call(&pool, "POST", path, &dp, assess("possible", false))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&pool, "POST", path, &coord, assess("possible", true))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        call(&pool, "POST", path, &coord, assess("possible", false))
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&pool, "POST", path, &coord, assess("possible", false))
            .await
            .status(),
        StatusCode::PRECONDITION_FAILED
    );
    sqlx::raw_sql("UPDATE shifts SET starts_at=now()-interval '5 minutes' WHERE id=3;
        INSERT INTO work_periods(shift_id,professional_id,entered_at,exited_at,manual_reason,recorded_by)
        SELECT 2,2,now()-interval '1 hour',now()-interval '30 minutes','Troca',id FROM users WHERE login='coord'").execute(&pool).await.unwrap();
    let changed = body(list().await).await;
    assert_eq!(changed.as_array().unwrap().len(), 1);
    assert_eq!(changed[0]["kind"], "late");
    assert_eq!(changed[0]["professional"], "Ana");
    assert_eq!(changed[0]["replacement"], "Bruno");
    assert!(changed[0]["reviewed_by"].is_null());
    sqlx::query("UPDATE shifts SET starts_at=now()-interval '15 minutes' WHERE id=3")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(body(list().await).await[0]["kind"], "waiting");
    let closed = || call(&pool, "GET", "/api/time/alerts?day=2025-02-01", &dp, None);
    assert_eq!(body(closed().await).await[0]["kind"], "missing");
    assert_eq!(
        call(
            &pool,
            "POST",
            "/api/time/alerts/1/review",
            &coord,
            assess("missing", true)
        )
        .await
        .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(body(closed().await).await[0]["absence"], true);
    let manual = json!({"version":1,"professional_id":2,"entered_at":"2025-01-31T19:00","exited_at":"2025-02-01T07:00","reason":"Substituição"});
    assert_eq!(
        call(&pool, "POST", "/api/time/1/manual", &coord, Some(manual))
            .await
            .status(),
        StatusCode::CREATED
    );
    assert_eq!(body(closed().await).await, json!([]));
}

#[sqlx::test]
async fn catalog_pictures_and_independent_pins(pool: PgPool) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (coord, dp) = seed(&pool).await;
    let site = |v| call(&pool, "PUT", "/api/catalog/locations/1", &coord, Some(v));
    let res = site(json!({"name":"Casa","latitude":0.0,"longitude":-45.0,"map_only":true})).await;
    assert_eq!(res.status(), StatusCode::OK);
    let pin = body(res).await;
    assert_eq!(pin["latitude"], 0.0);
    assert!(pin.get("radius_m").is_none());
    assert_eq!(
        site(json!({"name":"Casa","latitude":10,"map_only":true}))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let list = body(call(&pool, "GET", "/api/catalog/locations", &dp, None).await).await;
    assert!(list[0].get("longitude").is_none());
    let erased = body(site(json!({"name":"Casa","clear_geofence":true})).await).await;
    assert!(erased.get("latitude").is_none());

    let uri = "/api/catalog/professionals/1/photo";
    let update = |v| {
        call(
            &pool,
            "PUT",
            "/api/catalog/professionals/1",
            &coord,
            Some(v),
        )
    };
    assert_eq!(
        update(json!({"name":"Ana","photo":"AAAA"})).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .encode_image(&image::RgbImage::new(30, 30))
        .unwrap();
    let updated = body(update(json!({"name":"Ana","photo":STANDARD.encode(jpeg)})).await).await;
    assert_eq!(updated["photo_version"], 1);
    assert!(updated.get("photo").is_none());
    assert_eq!(
        call(&pool, "GET", uri, "", None).await.status(),
        StatusCode::UNAUTHORIZED
    );
    let kept = body(update(json!({"name":"Ana Rosa"})).await).await;
    assert_eq!(kept["photo_version"], 1);
    let photo = call(&pool, "GET", uri, &dp, None).await;
    assert_eq!(photo.status(), StatusCode::OK);
    assert_eq!(photo.headers()["content-type"], "image/jpeg");
    assert_eq!(
        call(
            &pool,
            "PUT",
            "/api/catalog/professionals/1",
            &dp,
            Some(json!({"name":"Ana","photo":""}))
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        update(json!({"name":"Ana","photo":""})).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        call(&pool, "GET", uri, &coord, None).await.status(),
        StatusCode::NOT_FOUND
    );
}
