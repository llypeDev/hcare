use crate::auth::CurrentUser;
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

type Error = (StatusCode, &'static str);
fn db(error: sqlx::Error) -> Error {
    eprintln!("Falha nos alertas: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível consultar ou registrar o alerta.",
    )
}

#[derive(Deserialize)]
pub struct Day {
    day: String,
}
#[derive(Serialize, sqlx::FromRow)]
pub struct Alert {
    id: i32,
    version: i32,
    entry_id: i32,
    kind: String,
    professional: String,
    replacement: Option<String>,
    location: String,
    starts_at: String,
    ends_at: String,
    first_entry: Option<String>,
    minutes: i32,
    late_minutes: i32,
    absence_minutes: i32,
    reviewed_by: Option<String>,
    reviewed_at: Option<String>,
    note: Option<String>,
    absence: Option<bool>,
    whatsapp_state: Option<String>,
}

pub async fn list(
    State(pool): State<PgPool>,
    Query(input): Query<Day>,
) -> Result<Json<Vec<Alert>>, Error> {
    let day = NaiveDate::parse_from_str(&input.day, "%Y-%m-%d")
        .map_err(|_| (StatusCode::BAD_REQUEST, "Data inválida."))?;
    sqlx::query_as(
        "SELECT a.id,a.version,a.entry_id,a.kind,p.name AS professional,l.name AS location,
           actual.name AS replacement,
           (SELECT n.state FROM whatsapp_alert_status n
             WHERE (n.shift_id,n.version,n.kind,n.entry_id)=
                 (a.id,a.version,CASE WHEN r.absence THEN 'confirmed' ELSE a.kind END,a.entry_id)
             ORDER BY n.attempt DESC LIMIT 1) AS whatsapp_state,
           to_char(a.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS starts_at,
           to_char(a.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS ends_at,
           to_char(a.entered_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI:SS') AS first_entry,
           floor(extract(epoch FROM coalesce(a.entered_at,least(now(),a.ends_at))-a.starts_at)/60)::int AS minutes,
           a.late_minutes,a.absence_minutes,u.name AS reviewed_by,r.note,r.absence,
           to_char(r.reviewed_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS reviewed_at
         FROM attendance_alerts a JOIN professionals p ON p.id=a.professional_id
         JOIN locations l ON l.id=a.location_id
         LEFT JOIN work_periods w ON w.id=a.entry_id
         LEFT JOIN professionals actual ON actual.id=w.professional_id AND actual.id<>p.id
         LEFT JOIN attendance_reviews r ON (r.shift_id,r.version,r.kind,r.entry_id)=(a.id,a.version,a.kind,a.entry_id)
         LEFT JOIN users u ON u.id=r.reviewed_by
         WHERE a.starts_at < (($1::date+1)::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND a.ends_at > ($1::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
         ORDER BY r.reviewed_at IS NOT NULL,
           CASE a.kind WHEN 'possible' THEN 1 WHEN 'waiting' THEN 2 WHEN 'missing' THEN 3 ELSE 4 END,
           a.starts_at,a.id"
    ).bind(day).fetch_all(&pool).await.map(Json).map_err(db)
}

#[derive(Deserialize)]
pub struct Review {
    version: i32,
    entry_id: i32,
    kind: String,
    note: String,
    absence: bool,
}

pub async fn review(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Review>,
) -> Result<StatusCode, Error> {
    let note = input.note.trim();
    if !(1..=500).contains(&note.chars().count()) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Informe a conclusão em até 500 caracteres.",
        ));
    }
    if input.absence && input.kind != "missing" {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Confirme falta somente após o término, sem entrada registrada.",
        ));
    }
    let stale = (
        StatusCode::PRECONDITION_FAILED,
        "O alerta mudou ou já foi conferido. Atualize a lista.",
    );
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("SELECT id FROM shifts WHERE id=$1 AND version=$2 FOR UPDATE")
        .bind(id)
        .bind(input.version)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(stale)?;
    sqlx::query(
        "INSERT INTO attendance_reviews(shift_id,version,kind,entry_id,reviewed_by,note,absence)
         SELECT id,version,kind,entry_id,$5,$6,$7 FROM attendance_alerts
         WHERE id=$1 AND version=$2 AND kind=$3 AND entry_id=$4
         ON CONFLICT DO NOTHING RETURNING shift_id",
    )
    .bind(id)
    .bind(input.version)
    .bind(input.kind)
    .bind(input.entry_id)
    .bind(user.id)
    .bind(note)
    .bind(input.absence)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(stale)?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}
