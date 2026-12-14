mod auth;
mod alerts;
mod geolocation;
mod catalog;
mod coverage;
mod operations;
mod create_shift;
mod series;
mod timekeeping;
mod week;
mod whatsapp;
use operations::integration;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    middleware,
    routing::{get, post, put},
};
use serde::Serialize;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::env;
use tower_http::services::{ServeDir, ServeFile};

#[derive(Serialize, sqlx::FromRow)]
struct Shift {
    id: i32,
    needs_coverage: bool,
    location: String,
    professional: String,
    starts_at: String,
    ends_at: String,
}

async fn today(State(pool): State<PgPool>) -> Result<Json<Vec<Shift>>, StatusCode> {
    sqlx::query_as::<_, Shift>(
        r#"WITH bounds AS (
            SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date AS day
        )
        SELECT s.id, q.id IS NOT NULL AS needs_coverage, l.name AS location, p.name AS professional,
               to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo', 'DD/MM HH24:MI') AS starts_at,
               to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo', 'DD/MM HH24:MI') AS ends_at
        FROM shifts s
        LEFT JOIN coverage_queue q ON q.id = s.id
        JOIN professionals p ON p.id = s.professional_id
        JOIN locations l ON l.id = s.location_id
        CROSS JOIN bounds b
        WHERE s.starts_at < ((b.day + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo')
          AND s.ends_at > (b.day::timestamp AT TIME ZONE 'America/Sao_Paulo')
        ORDER BY s.starts_at, s.id"#,
    )
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(|error| {
        eprintln!("Falha ao consultar plantões: {error}");
        StatusCode::SERVICE_UNAVAILABLE
    })
}

#[cfg(test)]
mod tests;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("check-whatsapp") {
        return Ok(whatsapp::check::run(&args[1..]).await?);
    }
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&env::var("DATABASE_URL")?)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    match args.first().map(String::as_str) {
        Some("set-user") => return Ok(auth::set_user(&pool, &args[1..]).await?),
        Some("disable-user") => return Ok(auth::disable_user(&pool, &args[1..]).await?),
        Some(other) => return Err(format!("Comando desconhecido: {other}").into()),
        None => {}
    }
    let addr = env::var("API_ADDR").unwrap_or_else(|_| "127.0.0.1:3001".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    whatsapp::notifications::start(pool.clone());
    println!("API disponível em http://{}", listener.local_addr()?);
    axum::serve(listener, app(pool)).await?;
    Ok(())
}

fn app(pool: PgPool) -> Router {
    let session = || middleware::from_fn_with_state(pool.clone(), auth::require_session);
    // Any signed-in profile.
    let account = Router::new()
        .route("/api/time", get(timekeeping::list))
        .route("/api/time/{id}/punch", post(timekeeping::punch))
        .route("/api/time/checks/{id}", post(geolocation::check))
        .route("/api/auth/me", get(auth::me))
        .route("/api/auth/password", post(auth::change_password))
        .route_layer(session());
    // Coordination only, including the listing.
    let coordination = Router::new()
        .route("/api/billing", get(operations::billing::list).post(operations::billing::create))
        .route("/api/billing/{id}/close", post(operations::billing::close))
        .route("/api/billing/{id}/integration", get(integration::details))
        .route("/api/billing/{id}/bank", post(integration::bank::link))
        .route("/api/billing/{id}/invoice", put(integration::invoice::draft))
        .route("/api/billing/{id}/invoice/issue", post(integration::invoice::issue))
        .route("/api/billing/{id}/refresh", post(integration::refresh))
        .route("/api/stock", get(operations::stock::list).post(operations::stock::create))
        .route("/api/stock/{id}/movements", get(operations::stock::history).post(operations::stock::adjust))
        .route("/api/time/alerts/whatsapp", get(whatsapp::notifications::status).put(whatsapp::notifications::configure))
        .route("/api/whatsapp/session", get(whatsapp::overview).post(whatsapp::wppconnect::connect))
        .route("/api/users", get(auth::list_users).post(auth::create_user))
        .route("/api/users/{id}", put(auth::update_user))
        .route_layer(middleware::from_fn(auth::editor_only))
        .route_layer(session());
    // Administrative profiles read. Writes need the coordination profile.
    let protected = Router::new()
        .route("/api/catalog/professionals/{id}/photo", get(catalog::photo))
        .route("/api/time/{id}/manual", post(timekeeping::manual))
        .route("/api/time/alerts", get(alerts::list))
        .route("/api/time/alerts/{id}/review", post(alerts::review))
        .route("/api/time/periods/{id}/void", post(timekeeping::void_period))
        .route("/api/payroll", get(timekeeping::payroll))
        .route(
            "/api/catalog/{kind}",
            get(catalog::list).post(catalog::create),
        )
        .route("/api/catalog/{kind}/{id}", put(catalog::update))
        .route("/api/shifts", post(create_shift::create))
        .route("/api/coverage", get(coverage::list))
        .route("/api/coverage/history", get(coverage::history))
        .route("/api/coverage/{id}", put(coverage::manual))
        .route("/api/coverage/{id}/candidates", get(coverage::candidates))
        .route("/api/coverage/{id}/assign", post(coverage::assign))
        .route("/api/shifts/{id}/confirmation", post(whatsapp::send))
        .route("/api/shifts/{id}/copies", post(create_shift::duplicate))
        .route(
            "/api/shifts/{id}/future",
            put(series::update).delete(series::remove),
        )
        .route(
            "/api/shifts/{id}",
            put(create_shift::update).delete(create_shift::remove),
        )
        .route("/api/shifts/today", get(today))
        .route("/api/shifts/week", get(week::list))
        .route_layer(middleware::from_fn(auth::writes_need_editor))
        .route_layer(session());
    let router = Router::new()
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route(
            "/webhooks/whatsapp",
            get(whatsapp::meta::verify).post(whatsapp::meta::receive),
        )
        .route("/webhooks/wppconnect/{token}", post(whatsapp::wppconnect::receive))
        .route("/webhooks/asaas", post(integration::webhook))
        .merge(account)
        .merge(coordination)
        .merge(protected)
        .with_state(pool);
    // In production the API also serves the built panel, so one domain covers both.
    match env::var("STATIC_DIR") {
        Ok(dir) if !dir.trim().is_empty() => {
            let index = ServeFile::new(std::path::Path::new(&dir).join("index.html"));
            router.fallback_service(ServeDir::new(&dir).fallback(index))
        }
        _ => router,
    }
}
