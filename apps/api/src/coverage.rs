use crate::auth::CurrentUser;
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

type Error = (StatusCode, &'static str);
const STALE: Error = (
    StatusCode::PRECONDITION_FAILED,
    "O plantão mudou, foi excluído ou terminou. Atualize a lista antes de continuar.",
);

fn db(error: sqlx::Error) -> Error {
    if let Some(reason) = crate::timekeeping::protected_plan(&error) {
        return reason;
    }
    eprintln!("Falha ao processar cobertura: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível processar a cobertura.",
    )
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Opening {
    id: i32,
    version: i32,
    professional: String,
    role: Option<String>,
    location: String,
    starts_at: String,
    ends_at: String,
    started: bool,
    requested_by: Option<String>,
}

pub async fn list(State(pool): State<PgPool>) -> Result<Json<Vec<Opening>>, Error> {
    sqlx::query_as(
        "SELECT q.id, q.version, p.name AS professional, p.role, l.name AS location,
           to_char(q.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS starts_at,
           to_char(q.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS ends_at,
           q.starts_at <= now() AS started, u.name AS requested_by
         FROM coverage_queue q JOIN professionals p ON p.id=q.professional_id
         JOIN locations l ON l.id=q.location_id LEFT JOIN users u ON u.id=q.coverage_by
         ORDER BY q.starts_at, q.id",
    )
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(db)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Substitution {
    id: i32,
    version: i32,
    professional: String,
    replacement: String,
    location: String,
    starts_at: String,
    ends_at: String,
    assigned_at: String,
    assigned_by: String,
    requested_by: Option<String>,
}

pub async fn history(State(pool): State<PgPool>) -> Result<Json<Vec<Substitution>>, Error> {
    sqlx::query_as(
        "SELECT h.shift_id AS id, h.version, p.name AS professional, r.name AS replacement,
           l.name AS location, u.name AS assigned_by, origin.name AS requested_by,
           to_char(h.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS starts_at,
           to_char(h.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS ends_at,
           to_char(h.assigned_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS assigned_at
         FROM substitutions h JOIN professionals p ON p.id=h.previous_id
         JOIN professionals r ON r.id=h.replacement_id JOIN locations l ON l.id=h.location_id
         JOIN users u ON u.id=h.assigned_by LEFT JOIN users origin ON origin.id=h.requested_by
         ORDER BY h.assigned_at DESC, h.shift_id DESC LIMIT 100"
    ).fetch_all(&pool).await.map(Json).map_err(db)
}

#[derive(Deserialize)]
pub struct Manual {
    version: i32,
    open: bool,
}

// A manual withdrawal supersedes any prior WhatsApp request for this occurrence.
pub async fn manual(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Manual>,
) -> Result<StatusCode, Error> {
    let changed = sqlx::query(
        "UPDATE shifts s SET coverage_by=$3, version=version+1
         WHERE id=$1 AND version=$2 AND ends_at>clock_timestamp()
           AND (coverage_by IS NULL) = ($3::integer IS NOT NULL)
           AND NOT EXISTS (SELECT 1 FROM shift_confirmations c WHERE c.shift_id=s.id
             AND c.version=s.version AND c.state='declined')",
    )
    .bind(id)
    .bind(input.version)
    .bind(input.open.then_some(user.id))
    .execute(&pool)
    .await
    .map_err(db)?;
    if changed.rows_affected() == 0 {
        return Err(STALE);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Version {
    version: i32,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Candidate {
    id: i32,
    name: String,
    role: Option<String>,
}

pub async fn candidates(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
    Query(input): Query<Version>,
) -> Result<Json<Vec<Candidate>>, Error> {
    sqlx::query_scalar::<_, i32>("SELECT id FROM coverage_queue WHERE id=$1 AND version=$2")
        .bind(id)
        .bind(input.version)
        .fetch_optional(&pool)
        .await
        .map_err(db)?
        .ok_or(STALE)?;
    sqlx::query_as(
        "SELECT id, name, role FROM coverage_candidates
         WHERE shift_id=$1 AND version=$2 ORDER BY lower(name), id",
    )
    .bind(id)
    .bind(input.version)
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(db)
}

#[derive(Deserialize)]
pub struct Assignment {
    version: i32,
    professional_id: i32,
}

pub async fn assign(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Assignment>,
) -> Result<StatusCode, Error> {
    let mut tx = pool.begin().await.map_err(db)?;
    // Use the same lock order as shift creation and series editing. Check availability
    // again in a fresh statement after any competing booking has committed.
    sqlx::query("SELECT id FROM professionals WHERE id=$1 FOR NO KEY UPDATE")
        .bind(input.professional_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Profissional não encontrado.",
        ))?;
    sqlx::query("SELECT id FROM shifts WHERE id=$1 AND version=$2 FOR NO KEY UPDATE")
        .bind(id)
        .bind(input.version)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(STALE)?;
    let previous: i32 = sqlx::query_scalar(
        "SELECT professional_id FROM coverage_queue WHERE id=$1 AND ends_at>clock_timestamp()",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(STALE)?;
    if previous == input.professional_id {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Escolha outro profissional.",
        ));
    }
    let inserted = sqlx::query(
        "INSERT INTO substitutions (shift_id, version, location_id, starts_at, ends_at,
            previous_id, replacement_id, requested_by, assigned_by)
         SELECT s.id, s.version, s.location_id, s.starts_at, s.ends_at, s.professional_id,
            c.id, s.coverage_by, $3
         FROM shifts s JOIN coverage_candidates c ON c.shift_id=s.id
         WHERE s.id=$1 AND c.id=$2",
    )
    .bind(id)
    .bind(input.professional_id)
    .bind(user.id)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    if inserted.rows_affected() == 0 {
        return Err((
            StatusCode::CONFLICT,
            "Conflito de horário. Atualize a lista e escolha outro profissional.",
        ));
    }
    let changed = sqlx::query(
        "UPDATE shifts s SET professional_id=p.id, professional=p.name, version=s.version+1,
            coverage_by=NULL FROM professionals p
         WHERE s.id=$1 AND p.id=$2 AND s.ends_at>clock_timestamp()",
    )
    .bind(id)
    .bind(input.professional_id)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    if changed.rows_affected() == 0 {
        return Err(STALE);
    }
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}
