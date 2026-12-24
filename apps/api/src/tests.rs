use super::*;
mod attendance;
mod connections;
mod operations;
mod pay_run;
use axum::{
    extract::{Path, Query},
    response::Response,
};
use chrono::{Datelike, Days, NaiveDate};
use serde_json::{Value, json};

fn input<T: serde::de::DeserializeOwned>(value: Value) -> Json<T> {
    Json(serde_json::from_value(value).unwrap())
}

async fn body(response: Response) -> Value {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// Covers the scheduling SQL end to end: conflicts, renamed catalog entries,
/// weekly series, confirmation kept across the series link, previews and the listings.
#[sqlx::test]
async fn schedule_flow(pool: PgPool) {
    let state = || State(pool.clone());
    let entry = |kind, value| catalog::create(state(), Path(kind), input(value));
    let Ok((_, Json(ana))) = entry(
        catalog::Catalog::Professionals,
        json!({"name":"Ana","phone":"(11) 00000-0000"}),
    )
    .await
    else {
        panic!("professional")
    };
    let Ok((_, Json(home))) = entry(catalog::Catalog::Locations, json!({"name":"Casa"})).await
    else {
        panic!("location")
    };
    let ana = serde_json::to_value(ana).unwrap()["id"].clone();
    let home = serde_json::to_value(home).unwrap()["id"].clone();

    // A far-future Monday keeps every occurrence in the future of the series.
    let day = NaiveDate::from_ymd_opt(2099, 1, 5).unwrap();
    let monday = day - Days::new(day.weekday().num_days_from_monday().into());
    let at = |offset: u64, time: &str| format!("{}T{time}", monday + Days::new(offset));
    let night = json!({"professional_id":ana,"location_id":home,
        "starts_at":at(0,"19:00"),"ends_at":at(1,"07:00")});

    let Ok((status, Json(created))) = create_shift::create(state(), input(night.clone())).await
    else {
        panic!("create")
    };
    assert_eq!(status, StatusCode::CREATED);
    let id = serde_json::to_value(created).unwrap()["id"]
        .as_i64()
        .unwrap() as i32;

    // A shift that starts when another ends is consecutive, not a conflict.
    let mut next = night.clone();
    next["starts_at"] = at(1, "07:00").into();
    next["ends_at"] = at(1, "13:00").into();
    assert!(create_shift::create(state(), input(next)).await.is_ok());

    // Conflicts show the current name of a renamed location.
    assert!(
        catalog::update(
            state(),
            Path((catalog::Catalog::Locations, home.as_i64().unwrap() as i32)),
            input(json!({"name":"Casa Nova"})),
        )
        .await
        .is_ok()
    );
    let Err(conflict) = create_shift::create(state(), input(night.clone())).await else {
        panic!("overlap accepted")
    };
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    let conflict = body(conflict).await;
    assert_eq!(conflict[0]["id"], id);
    assert_eq!(conflict[0]["location"], "Casa Nova");

    // Linking the shift to a weekly series keeps the answer the professional already gave.
    sqlx::query(
        "INSERT INTO shift_confirmations (shift_id,version,recipient,state) VALUES ($1,1,'5511000000000','confirmed')",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    let copies = |dates: Value| {
        create_shift::duplicate(
            state(),
            Path(id),
            input(json!({"weekly":true,"version":1,"dates":dates})),
        )
    };
    let dates = json!([
        (monday + Days::new(7)).to_string(),
        (monday + Days::new(14)).to_string()
    ]);
    assert_eq!(copies(dates).await.unwrap(), StatusCode::CREATED);
    let too_many: Vec<String> = (1..=105)
        .map(|week| (monday + Days::new(7 * week)).to_string())
        .collect();
    assert_eq!(
        copies(json!(too_many)).await.unwrap_err().status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let Json(week) = week::list(state(), Query(serde_json::from_value(json!({"start":monday.to_string()})).unwrap()))
        .await
        .unwrap();
    let week = serde_json::to_value(week).unwrap();
    let booking = week
        .as_array()
        .unwrap()
        .iter()
        .find(|booking| booking["id"] == id)
        .unwrap();
    assert_eq!(booking["version"], 2);
    assert_eq!(booking["weekly_series_id"], id);
    assert_eq!(booking["confirmation_state"], "confirmed");
    assert_eq!(booking["location"], "Casa Nova");

    // Series removal: the first call is a preview, and only a matching confirmation deletes.
    let (status, Json(items)) = series::remove(state(), Path(id), input(json!({"version":2})))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    let items = serde_json::to_value(items).unwrap();
    assert_eq!(items.as_array().unwrap().len(), 3);
    assert_eq!(items[0]["professional"], "Ana");
    assert_eq!(items[0]["location"], "Casa Nova");

    // Series edit: moving every occurrence one hour later still touches the 07:00 shift.
    let mut later = night.clone();
    later["version"] = 2.into();
    later["starts_at"] = at(0, "20:00").into();
    later["ends_at"] = at(1, "08:00").into();
    let (status, Json(preview)) = series::update(state(), Path(id), input(later.clone()))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::CONFLICT);
    let preview = serde_json::to_value(preview).unwrap();
    assert_eq!(preview["members"].as_array().unwrap().len(), 3);
    let conflicts = preview["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1);
    assert!(conflicts[0].as_str().unwrap().contains("Casa Nova"));
    later["confirmation"] = preview;
    let (status, _) = series::update(state(), Path(id), input(later))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK);

    let (status, _) = series::remove(
        state(),
        Path(id),
        input(json!({"version":3,"confirmation":items})),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "stale preview must not delete");
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM shifts WHERE weekly_series_id=$1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, 3);

    assert!(today(state()).await.is_ok());
}

async fn call(pool: &PgPool, method: &str, uri: &str, cookie: &str, json: Option<Value>) -> Response {
    use tower::ServiceExt;
    let mut request = axum::http::Request::builder().method(method).uri(uri);
    if !cookie.is_empty() {
        request = request.header("cookie", cookie);
    }
    let body = match json {
        Some(value) => {
            request = request.header("content-type", "application/json");
            axum::body::Body::from(value.to_string())
        }
        None => axum::body::Body::empty(),
    };
    app(pool.clone())
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap()
}

async fn sign_in(pool: &PgPool, login: &str, password: &str) -> Response {
    let credentials = json!({"login":login,"password":password});
    call(pool, "POST", "/api/auth/login", "", Some(credentials)).await
}

fn session(response: &Response) -> String {
    let cookie = response.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    cookie.split(';').next().unwrap().to_owned()
}

#[sqlx::test]
async fn coverage_flow(pool: PgPool) {
    auth::test_user(&pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    let coord = session(&sign_in(&pool, "coord", "senha-de-teste-1").await);
    let dp = session(&sign_in(&pool, "dp", "senha-de-teste-2").await);
    sqlx::raw_sql(
        "INSERT INTO professionals(name,role) VALUES ('Ana','Cuidador'),('Beto','Cuidador'),('Caio',NULL);
         INSERT INTO locations(name) VALUES ('Casa');
         INSERT INTO shifts(professional_id, location_id, professional, location, starts_at, ends_at, weekly_series_id)
         VALUES (1,1,'Ana','Casa','2099-01-04 19:00-03','2099-01-05 07:00-03',1),
                (1,1,'Ana','Casa','2099-01-11 19:00-03','2099-01-12 07:00-03',1),
                (2,1,'Beto','Casa','2099-01-05 07:00-03','2099-01-05 08:00-03',NULL),
                (1,1,'Ana','Casa',now()-interval '2 hours',now()-interval '1 hour',NULL);
         INSERT INTO shift_confirmations(shift_id,version,recipient,state)
         VALUES (1,1,'test','declined'),(2,1,'test','sent'),(4,1,'test','declined');"
    ).execute(&pool).await.unwrap();
    let queue = || call(&pool, "GET", "/api/coverage", &dp, None);
    let openings = body(queue().await).await;
    assert_eq!(openings.as_array().unwrap().len(), 1);
    assert_eq!(openings[0]["starts_at"], "04/01/2099 19:00");
    assert!(openings[0]["requested_by"].is_null());
    let candidates = || call(&pool, "GET", "/api/coverage/1/candidates?version=1", &coord, None);
    let choices = body(candidates().await).await;
    assert_eq!(choices.as_array().unwrap().len(), 2);
    assert_eq!(choices[0]["name"], "Beto");
    sqlx::query("INSERT INTO shifts(professional_id, location_id, professional, location, starts_at, ends_at)
                 VALUES (3,1,'Caio','Casa','2099-01-05 01:00-03','2099-01-05 02:00-03')")
        .execute(&pool).await.unwrap();
    assert_eq!(body(candidates().await).await.as_array().unwrap().len(), 1);
    let path = "/api/coverage/1/assign";
    let payload = |id: i32| Some(json!({"version":1,"professional_id":id}));
    let assign = |id| call(&pool, "POST", path, &coord, payload(id));
    assert_eq!(call(&pool, "POST", path, &dp, payload(2)).await.status(), StatusCode::FORBIDDEN);
    assert_eq!(assign(3).await.status(), StatusCode::CONFLICT);
    assert_eq!(assign(1).await.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let (a, b) = tokio::join!(assign(2), assign(2));
    let mut results = [a.status(), b.status()];
    results.sort();
    assert_eq!(results, [StatusCode::NO_CONTENT, StatusCode::PRECONDITION_FAILED]);
    assert_eq!(body(queue().await).await, json!([]));
    let rows: Vec<(i32,i32,i32)> = sqlx::query_as(
        "SELECT professional_id,version,weekly_series_id FROM shifts WHERE weekly_series_id=1 ORDER BY id"
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(rows, [(2,2,1), (1,1,1)]);
    let manual = |version: i32, open: bool| call(&pool, "PUT", "/api/coverage/2", &coord,
        Some(json!({"version":version,"open":open})));
    assert_eq!(manual(1,true).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(manual(1,true).await.status(), StatusCode::PRECONDITION_FAILED);
    assert_eq!(body(queue().await).await[0]["requested_by"], "coord");
    assert_eq!(manual(2,false).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(body(queue().await).await, json!([]));
    sqlx::query("DELETE FROM shifts WHERE id=1").execute(&pool).await.unwrap();
    let history = body(call(&pool, "GET", "/api/coverage/history", &dp, None).await).await;
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(history[0]["professional"], "Ana");
    assert_eq!(history[0]["replacement"], "Beto");
    assert_eq!(history[0]["assigned_by"], "coord");
    assert_eq!(history[0]["ends_at"], "05/01/2099 07:00");
}

/// Sessions guard the administrative API, and only coordination may write.
#[sqlx::test]
async fn login_and_profiles(pool: PgPool) {
    auth::test_user(&pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    let professional = || Some(json!({"name":"Ana"}));
    let catalog = "/api/catalog/professionals";

    for uri in ["/api/shifts/today", "/api/auth/me", catalog] {
        let response = call(&pool, "GET", uri, "", None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{uri}");
    }
    let forged = call(&pool, "GET", catalog, "homecare_session=forjado", None).await;
    assert_eq!(forged.status(), StatusCode::UNAUTHORIZED);
    let anonymous = call(&pool, "POST", catalog, "", professional()).await;
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    assert_eq!(
        sign_in(&pool, "coord", "senha errada").await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        sign_in(&pool, "ninguem", "senha-de-teste-1").await.status(),
        StatusCode::UNAUTHORIZED
    );

    let response = sign_in(&pool, " Coord ", "senha-de-teste-1").await;
    assert_eq!(response.status(), StatusCode::OK);
    let coord = session(&response);
    assert_eq!(body(response).await["role"], "coordenacao");
    let created = call(&pool, "POST", catalog, &coord, professional()).await;
    assert_eq!(created.status(), StatusCode::CREATED);

    let dp = session(&sign_in(&pool, "dp", "senha-de-teste-2").await);
    let channel = "/api/time/alerts/whatsapp";
    for method in ["GET","PUT"] {
        assert_eq!(call(&pool,method,channel,"",None).await.status(),StatusCode::UNAUTHORIZED);
        assert_eq!(call(&pool,method,channel,&dp,None).await.status(),StatusCode::FORBIDDEN);
    }
    let pairing = "/api/whatsapp/session";
    for method in ["GET","POST"] {
        assert_eq!(call(&pool,method,pairing,"",None).await.status(),StatusCode::UNAUTHORIZED);
        assert_eq!(call(&pool,method,pairing,&dp,None).await.status(),StatusCode::FORBIDDEN);
    }
    let info=body(call(&pool,"GET",channel,&coord,None).await).await;
    assert_eq!(info["enabled"],false);
    assert_eq!(info["history"],json!([]));
    assert!(info.get("access").is_none());
    assert!(info.get("recipient").is_none());
    let me = call(&pool, "GET", "/api/auth/me", &dp, None).await;
    assert_eq!(body(me).await["role"], "dp");
    let listed = call(&pool, "GET", catalog, &dp, None).await;
    assert_eq!(listed.status(), StatusCode::OK);
    let denied = call(&pool, "POST", catalog, &dp, professional()).await;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let denied = call(&pool, "DELETE", "/api/shifts/1?version=1", &dp, None).await;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    let stored: String = sqlx::query_scalar("SELECT string_agg(token_hash, ',') FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!stored.contains(coord.split('=').nth(1).unwrap()));

    let out = call(&pool, "POST", "/api/auth/logout", &coord, None).await;
    assert_eq!(out.status(), StatusCode::NO_CONTENT);
    let after = call(&pool, "GET", catalog, &coord, None).await;
    assert_eq!(after.status(), StatusCode::UNAUTHORIZED);

    // The WhatsApp webhook keeps its own verification and needs no session.
    let webhook = call(&pool, "POST", "/webhooks/whatsapp", "", Some(json!({}))).await;
    assert_ne!(webhook.status(), StatusCode::UNAUTHORIZED);
    // The unofficial provider's webhook is closed unless that provider and its token are set.
    let event = Some(json!({"event":"onmessage","session":"homecare"}));
    let webhook = call(&pool, "POST", "/webhooks/wppconnect/wrong-token", "", event).await;
    assert!(webhook.status().is_client_error() || webhook.status().is_server_error());
    assert_ne!(webhook.status(), StatusCode::UNAUTHORIZED);
}

/// Guessing is limited where it comes from: it never locks out someone else and
/// does not tell which logins exist.
#[sqlx::test]
async fn login_limits(pool: PgPool) {
    use tower::ServiceExt;
    auth::test_user(&pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    let coord = session(&sign_in(&pool, "coord", "senha-de-teste-1").await);
    let api = app(pool.clone());
    // The proxy reaches the API from an internal address and appends the visitor's.
    let send = |uri: &str, cookie: &str, forwarded: &str, json: Value| {
        let mut request = axum::http::Request::post(uri)
            .header("content-type", "application/json")
            .header("cookie", cookie)
            .header("x-forwarded-for", forwarded)
            .body(axum::body::Body::from(json.to_string()))
            .unwrap();
        let proxy = std::net::SocketAddr::from(([10, 0, 1, 5], 40000));
        request.extensions_mut().insert(axum::extract::ConnectInfo(proxy));
        api.clone().oneshot(request)
    };
    let enter = async |from: &str, login: &str, password: &str| {
        let credentials = json!({"login":login,"password":password});
        let response = send("/api/auth/login", "", from, credentials).await.unwrap();
        let status = response.status();
        let text = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status.as_u16(), text)
    };
    let locked = async || {
        let users = body(call(&pool, "GET", "/api/users", &coord, None).await).await;
        users.as_array().unwrap().iter().find(|user| user["login"] == "dp").unwrap().clone()
    };
    let (attacker, home) = ("203.0.113.7", "198.51.100.4");

    // The sixth attempt is refused, and an unknown login gets the very same answers.
    let (mut known, mut unknown) = (vec![], vec![]);
    for _ in 0..6 {
        known.push(enter(attacker, "dp", "senha errada").await);
        unknown.push(enter(attacker, "ninguem", "senha errada").await);
    }
    assert_eq!(known, unknown);
    assert_eq!(known.iter().map(|answer| answer.0).collect::<Vec<_>>(), [401, 401, 401, 401, 401, 429]);
    // There, the right password does not pass either, and a forged header changes nothing.
    for from in [attacker, "198.51.100.4, 203.0.113.7"] {
        assert_eq!(enter(from, " DP ", "senha-de-teste-2").await.0, 429);
    }
    // The owner of the login enters from elsewhere.
    assert_eq!(enter(home, "dp", "senha-de-teste-2").await.0, 200);

    // Parallel guesses cannot pass the limit together.
    let mut burst = tokio::task::JoinSet::new();
    for _ in 0..12 {
        burst.spawn(send("/api/auth/login", "", "203.0.113.8", json!({"login":"coord","password":"senha errada"})));
    }
    let answers = burst.join_all().await;
    let checked = answers.iter().filter(|answer| answer.as_ref().unwrap().status() == StatusCode::UNAUTHORIZED);
    assert_eq!(checked.count(), 5);

    // A new password frees the login at once, also where it was blocked.
    let dp = locked().await;
    assert_eq!(dp["locked"], false);
    let reset = json!({"name":"DP","role":"dp","active":true,"password":"senha-de-teste-3"});
    let reset = call(&pool, "PUT", &format!("/api/users/{}", dp["id"]), &coord, Some(reset)).await;
    assert_eq!(reset.status(), StatusCode::OK);
    assert_eq!(enter(attacker, "dp", "senha-de-teste-3").await.0, 200);

    // Many addresses together still lock the account. The answer is the one of a wrong password.
    let window = async |failures: i32, seconds: i32| {
        sqlx::query("UPDATE users SET failed_logins=$1, locked_until=now()+make_interval(secs => $2) WHERE login='dp'")
            .bind(failures).bind(seconds).execute(&pool).await.unwrap();
    };
    window(49, 60).await;
    let wrong = enter("203.0.113.9", "dp", "senha errada").await;
    assert_eq!(wrong.0, 401);
    assert_eq!(enter(home, "dp", "senha-de-teste-3").await, wrong);
    assert_eq!(locked().await["locked"], true);
    // The lock ends by itself, and one more wrong password does not bring it back.
    window(50, -1).await;
    assert_eq!(enter(home, "dp", "senha errada").await.0, 401);
    assert_eq!(enter(home, "dp", "senha-de-teste-3").await.0, 200);

    // The current password of an open session has the same limit.
    let mut answers = vec![];
    for _ in 0..6 {
        let change = json!({"current":"senha errada","new":"senha-de-teste-9"});
        answers.push(send("/api/auth/password", &coord, home, change).await.unwrap().status().as_u16());
    }
    assert_eq!(answers, [422, 422, 422, 422, 422, 429]);
}

/// Coordination manages users, and every profile changes its own password.
#[sqlx::test]
async fn user_management(pool: PgPool) {
    auth::test_user(&pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    let coord = session(&sign_in(&pool, "coord", "senha-de-teste-1").await);
    let dp = session(&sign_in(&pool, "dp", "senha-de-teste-2").await);
    let status = |response: Response| response.status();

    // The DP profile cannot even list users.
    assert_eq!(status(call(&pool, "GET", "/api/users", &dp, None).await), StatusCode::FORBIDDEN);
    assert_eq!(status(call(&pool, "GET", "/api/users", "", None).await), StatusCode::UNAUTHORIZED);

    let new = |login: &str, password: &str| json!({"login":login,"name":"Maria","role":"dp","password":password});
    let post = |value: Value| call(&pool, "POST", "/api/users", &coord, Some(value));
    assert_eq!(status(post(new("maria", "curta")).await), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(status(post(new("maria silva", "senha-de-teste-3")).await), StatusCode::UNPROCESSABLE_ENTITY);
    let created = post(new(" Maria ", "senha-de-teste-3")).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = body(created).await;
    assert_eq!(created["login"], "maria");
    assert!(created.get("password_hash").is_none());
    assert_eq!(status(post(new("maria", "senha-de-teste-3")).await), StatusCode::CONFLICT);
    let maria = format!("/api/users/{}", created["id"]);
    let maria_session = session(&sign_in(&pool, "maria", "senha-de-teste-3").await);

    let listed = body(call(&pool, "GET", "/api/users", &coord, None).await).await;
    assert_eq!(listed.as_array().unwrap().len(), 3);

    // Coordination cannot lock itself out, nor change its password without the current one.
    let me = body(call(&pool, "GET", "/api/auth/me", &coord, None).await).await;
    let own = format!("/api/users/{}", me["id"]);
    for change in [
        json!({"name":"Coord","role":"dp","active":true}),
        json!({"name":"Coord","role":"coordenacao","active":false}),
        json!({"name":"Coord","role":"coordenacao","active":true,"password":"senha-de-teste-9"}),
    ] {
        let response = call(&pool, "PUT", &own, &coord, Some(change)).await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    // A password reset ends the sessions of that user and replaces the password.
    let reset = json!({"name":"Maria Silva","role":"coordenacao","active":true,"password":"senha-de-teste-4"});
    let updated = call(&pool, "PUT", &maria, &coord, Some(reset)).await;
    assert_eq!(updated.status(), StatusCode::OK);
    assert_eq!(body(updated).await["role"], "coordenacao");
    assert_eq!(status(call(&pool, "GET", "/api/auth/me", &maria_session, None).await), StatusCode::UNAUTHORIZED);
    assert_eq!(status(sign_in(&pool, "maria", "senha-de-teste-3").await), StatusCode::UNAUTHORIZED);
    assert_eq!(status(sign_in(&pool, "maria", "senha-de-teste-4").await), StatusCode::OK);

    // Deactivation blocks the login.
    let off = json!({"name":"Maria Silva","role":"coordenacao","active":false});
    assert_eq!(status(call(&pool, "PUT", &maria, &coord, Some(off)).await), StatusCode::OK);
    assert_eq!(status(sign_in(&pool, "maria", "senha-de-teste-4").await), StatusCode::UNAUTHORIZED);

    // Own password: the DP profile may change it, the current one is required,
    // and the other sessions of the user end.
    let other = session(&sign_in(&pool, "dp", "senha-de-teste-2").await);
    let change = |current: &str, new: &str| {
        call(&pool, "POST", "/api/auth/password", &dp, Some(json!({"current":current,"new":new})))
    };
    assert_eq!(status(change("senha errada", "senha-de-teste-5").await), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(status(change("senha-de-teste-2", "curta").await), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(status(change("senha-de-teste-2", "senha-de-teste-5").await), StatusCode::NO_CONTENT);
    assert_eq!(status(call(&pool, "GET", "/api/auth/me", &dp, None).await), StatusCode::OK);
    assert_eq!(status(call(&pool, "GET", "/api/auth/me", &other, None).await), StatusCode::UNAUTHORIZED);
    assert_eq!(status(sign_in(&pool, "dp", "senha-de-teste-2").await), StatusCode::UNAUTHORIZED);
    assert_eq!(status(sign_in(&pool, "dp", "senha-de-teste-5").await), StatusCode::OK);
}

/// Access by module overrides the profile defaults and applies on the next request.
#[sqlx::test]
async fn access_by_module(pool: PgPool) {
    auth::test_user(&pool, "coord", "coordenacao", "senha-de-teste-1").await;
    auth::test_user(&pool, "dp", "dp", "senha-de-teste-2").await;
    let coord = session(&sign_in(&pool, "coord", "senha-de-teste-1").await);
    let dp = session(&sign_in(&pool, "dp", "senha-de-teste-2").await);
    let status = |response: Response| response.status();
    let get = |uri: &'static str| call(&pool, "GET", uri, &dp, None);

    let me = body(get("/api/auth/me").await).await;
    assert_eq!(me["access"]["escala"], "read");
    assert_eq!(me["access"]["estoque"], "none");
    let own = format!("/api/users/{}/access", body(call(&pool, "GET", "/api/auth/me", &coord, None).await).await["id"]);
    let path = format!("/api/users/{}/access", me["id"]);
    let set = |value: Value| call(&pool, "PUT", &path, &coord, Some(json!({"access":value})));

    // Only who manages users changes access, and never their own.
    let escalation = call(&pool, "PUT", &path, &dp, Some(json!({"access":{"usuarios":"write"}}))).await;
    assert_eq!(escalation.status(), StatusCode::FORBIDDEN);
    let mine = call(&pool, "PUT", &own, &coord, Some(json!({"access":{"escala":"none"}}))).await;
    assert_eq!(mine.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(status(set(json!({"estoque":"read"})).await), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(status(set(json!({"financeiro":"write"})).await), StatusCode::UNPROCESSABLE_ENTITY);

    let changed = set(json!({"escala":"none","estoque":"write","profissionais":"write"})).await;
    assert_eq!(changed.status(), StatusCode::OK);
    let changed = body(changed).await;
    assert_eq!(changed["custom"], true);
    assert_eq!(changed["access"]["ponto"], "read");
    assert_eq!(status(get("/api/shifts/today").await), StatusCode::FORBIDDEN);
    assert_eq!(status(get("/api/stock").await), StatusCode::OK);
    assert_eq!(status(get("/api/time?day=2099-01-05").await), StatusCode::OK);
    let entry = |uri: &'static str| call(&pool, "POST", uri, &dp, Some(json!({"name":"Ana","phone":"(11) 00000-0000","address":"Rua A"})));
    assert_eq!(status(entry("/api/catalog/professionals").await), StatusCode::CREATED);
    assert_eq!(status(entry("/api/catalog/locations").await), StatusCode::FORBIDDEN);

    // Without the catalog module, lists keep the names and drop the details.
    assert_eq!(status(call(&pool, "POST", "/api/catalog/locations", &coord, Some(json!({"name":"Casa","address":"Rua A"}))).await), StatusCode::CREATED);
    assert_eq!(body(get("/api/catalog/locations").await).await[0]["address"], "Rua A");
    assert_eq!(status(set(json!({"locais":"none","profissionais":"none","ponto":"none"})).await), StatusCode::OK);
    let places = body(get("/api/catalog/locations").await).await;
    assert_eq!(places[0]["name"], "Casa");
    assert!(places[0].get("address").is_none());
    assert!(body(get("/api/catalog/professionals").await).await[0].get("phone").is_none());
    assert_eq!(status(get("/api/time?day=2099-01-05").await), StatusCode::FORBIDDEN);
    assert_eq!(status(get("/api/time/alerts?day=2099-01-05").await), StatusCode::FORBIDDEN);

    // No module left that needs the catalogs.
    assert_eq!(status(set(json!({"escala":"none","coberturas":"none","ponto":"none","locais":"none","profissionais":"none"})).await), StatusCode::OK);
    assert_eq!(status(get("/api/catalog/locations").await), StatusCode::FORBIDDEN);

    // `null` restores the profile defaults, and so does a new profile.
    let reset = call(&pool, "PUT", &path, &coord, Some(json!({"access":null}))).await;
    assert_eq!(body(reset).await["custom"], false);
    assert_eq!(status(get("/api/shifts/today").await), StatusCode::OK);
    assert_eq!(status(get("/api/stock").await), StatusCode::FORBIDDEN);
    assert_eq!(status(set(json!({"escala":"none"})).await), StatusCode::OK);
    let promoted = call(&pool, "PUT", &path.replace("/access", ""), &coord,
        Some(json!({"name":"DP","role":"coordenacao","active":true}))).await;
    let promoted = body(promoted).await;
    assert_eq!(promoted["custom"], false);
    assert_eq!(promoted["access"]["escala"], "write");
}

/// Managing users is not a way into the other modules: nobody creates, changes or
/// takes over an account that reaches more than they do.
#[sqlx::test]
async fn access_ceiling(pool: PgPool) {
    for (login, role) in [("coord", "coordenacao"), ("gestora", "dp"), ("colega", "dp")] {
        auth::test_user(&pool, login, role, "senha-de-teste-1").await;
    }
    let coord = session(&sign_in(&pool, "coord", "senha-de-teste-1").await);
    let manager = session(&sign_in(&pool, "gestora", "senha-de-teste-1").await);
    let accounts = body(call(&pool, "GET", "/api/users", &coord, None).await).await;
    let user = |login: &str| {
        let account = accounts.as_array().unwrap().iter().find(|a| a["login"] == login).unwrap();
        format!("/api/users/{}", account["id"])
    };
    let (boss, own, peer) = (user("coord"), user("gestora"), user("colega"));
    let access = |uri: &str| format!("{uri}/access");
    let put = async |uri: &str, who: &str, value: Value| call(&pool, "PUT", uri, who, Some(value)).await.status();
    let post = async |who: &str, login: &str, role: &str| {
        let new = json!({"login":login,"name":"Nova","role":role,"password":"senha-de-teste-2"});
        call(&pool, "POST", "/api/users", who, Some(new)).await.status()
    };
    let (allowed, refused) = (StatusCode::OK, StatusCode::FORBIDDEN);

    // Coordination delegates the management of users to someone of the DP.
    assert_eq!(put(&access(&own), &coord, json!({"access":{"usuarios":"write"}})).await, allowed);

    // A new or promoted coordination account would open every module.
    assert_eq!(post(&manager, "nova", "coordenacao").await, refused);
    assert_eq!(put(&peer, &manager, json!({"name":"Colega","role":"coordenacao","active":true})).await, refused);
    // So would the password of an existing one. Blocking or demoting it is refused too.
    for change in [
        json!({"name":"Coord","role":"coordenacao","active":true,"password":"senha-de-teste-9"}),
        json!({"name":"Coord","role":"coordenacao","active":false}),
        json!({"name":"Coord","role":"dp","active":true}),
    ] {
        assert_eq!(put(&boss, &manager, change).await, refused);
    }
    assert_eq!(put(&access(&boss), &manager, json!({"access":{"folha":"none"}})).await, refused);
    assert_eq!(sign_in(&pool, "coord", "senha-de-teste-1").await.status(), allowed);
    // Levels the manager does not have cannot be granted, not even one step above.
    for grant in [json!({"integracoes":"write"}), json!({"folha":"write"})] {
        assert_eq!(put(&access(&peer), &manager, json!({"access":grant})).await, refused);
    }

    // Up to the manager's own level, everything keeps working.
    assert_eq!(put(&own, &manager, json!({"name":"Gestora","role":"dp","active":true})).await, allowed);
    assert_eq!(post(&manager, "nova", "dp").await, StatusCode::CREATED);
    assert_eq!(put(&access(&peer), &manager, json!({"access":{"usuarios":"write","folha":"none"}})).await, allowed);
    let reset = json!({"name":"Colega","role":"dp","active":true,"password":"senha-de-teste-3"});
    assert_eq!(put(&peer, &manager, reset.clone()).await, allowed);
    // An account that receives more than the manager has leaves their reach.
    assert_eq!(put(&access(&peer), &coord, json!({"access":{"estoque":"write"}})).await, allowed);
    assert_eq!(put(&peer, &manager, reset).await, refused);
    assert_eq!(put(&access(&peer), &manager, json!({"access":null})).await, refused);

    // Workers reach no module, so managing users alone is enough for their accounts.
    let only_users = json!({"access":{"escala":"none","coberturas":"none","ponto":"none","folha":"none",
        "profissionais":"none","locais":"none","usuarios":"write"}});
    assert_eq!(put(&access(&own), &coord, only_users).await, allowed);
    assert_eq!(post(&manager, "outra", "dp").await, refused);
    let ana = call(&pool, "POST", "/api/catalog/professionals", &coord, Some(json!({"name":"Ana"}))).await;
    assert_eq!(ana.status(), StatusCode::CREATED);
    let ana = json!({"login":"ana","name":"Ana","role":"profissional","professional_id":body(ana).await["id"],
        "active":true,"password":"senha-de-teste-4"});
    let created = call(&pool, "POST", "/api/users", &manager, Some(ana.clone())).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let worker = format!("/api/users/{}", body(created).await["id"]);
    assert_eq!(put(&worker, &manager, ana).await, allowed);

    // The limit is the effective access, not the profile: it also binds a restricted coordination.
    assert_eq!(post(&coord, "restrita", "coordenacao").await, StatusCode::CREATED);
    let restricted = session(&sign_in(&pool, "restrita", "senha-de-teste-2").await);
    let id = &body(call(&pool, "GET", "/api/auth/me", &restricted, None).await).await["id"];
    let account = format!("/api/users/{id}");
    assert_eq!(put(&access(&account), &coord, json!({"access":{"folha":"none"}})).await, allowed);
    assert_eq!(post(&restricted, "outra", "coordenacao").await, refused);
    let takeover = json!({"name":"Coord","role":"coordenacao","active":true,"password":"senha-de-teste-9"});
    assert_eq!(put(&boss, &restricted, takeover).await, refused);
    // Even the DP default reads the payroll, which this user does not reach.
    assert_eq!(post(&restricted, "outra", "dp").await, refused);
    assert_eq!(put(&account, &restricted, json!({"name":"Restrita","role":"coordenacao","active":true})).await, allowed);
}
