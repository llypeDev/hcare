use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

#[derive(Deserialize)]
pub struct WeekQuery {
    start: String,
    professional_id: Option<i32>,
    location_id: Option<i32>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Booking {
    professional_id: i32,
    professional: String,
    id: Option<i32>,
    version: Option<i32>,
    confirmation_state: Option<String>,
    manual_coverage: bool,
    weekly_series_id: Option<i32>,
    location_id: Option<i32>,
    location: Option<String>,
    starts_at: Option<String>,
    ends_at: Option<String>,
}

pub async fn list(
    State(pool): State<PgPool>,
    Query(query): Query<WeekQuery>,
) -> Result<Json<Vec<Booking>>, StatusCode> {
    let monday =
        NaiveDate::parse_from_str(&query.start, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    if monday.weekday() != Weekday::Mon {
        return Err(StatusCode::BAD_REQUEST);
    }
    sqlx::query_as(
        r#"SELECT p.id AS professional_id, p.name AS professional, s.id, s.version, c.state AS confirmation_state, s.weekly_series_id, s.location_id, l.name AS location,
              s.coverage_by IS NOT NULL AS manual_coverage,
              to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD"T"HH24:MI') AS starts_at,
              to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD"T"HH24:MI') AS ends_at
           FROM professionals p
           LEFT JOIN shifts s ON s.professional_id = p.id
             AND s.ends_at > ($1::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
             AND s.starts_at < (($1::date + 7)::timestamp AT TIME ZONE 'America/Sao_Paulo')
           LEFT JOIN locations l ON l.id = s.location_id
           LEFT JOIN shift_confirmations c ON c.shift_id=s.id AND c.version=s.version
           WHERE ($2::integer IS NULL OR p.id = $2)
             AND ($3::integer IS NULL OR s.location_id = $3)
           ORDER BY lower(p.name), p.id, s.starts_at, s.id"#,
    ).bind(monday).bind(query.professional_id).bind(query.location_id)
    .fetch_all(&pool).await.map(Json).map_err(|error| {
        eprintln!("Falha ao carregar escala semanal: {error}");
        StatusCode::SERVICE_UNAVAILABLE
    })
}
