use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

#[derive(Deserialize)]
pub struct NewShift {
    professional_id: i32,
    location_id: i32,
    starts_at: String,
    ends_at: String,
    #[serde(default)]
    acknowledged_conflicts: Vec<i32>,
    version: Option<i32>,
}

#[derive(Serialize)]
pub struct CreatedShift {
    id: i32,
}

#[derive(Deserialize)]
pub struct ShiftVersion {
    version: i32,
}

pub async fn remove(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
    Query(expected): Query<ShiftVersion>,
) -> Result<StatusCode, (StatusCode, &'static str)> {
    let result = sqlx::query("DELETE FROM shifts WHERE id = $1 AND version = $2")
        .bind(id)
        .bind(expected.version)
        .execute(&pool)
        .await
        .map_err(|error| {
            if let Some(reason) = crate::timekeeping::protected_plan(&error) {
                return reason;
            }
            eprintln!("Falha ao excluir plantão: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Não foi possível excluir o plantão.",
            )
        })?;
    if result.rows_affected() == 0 {
        return Err((
            StatusCode::PRECONDITION_FAILED,
            "O plantão foi alterado ou já foi excluído. Feche esta janela para atualizar a escala.",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow)]
struct Conflict {
    id: i32,
    location: String,
    starts_at: String,
    ends_at: String,
}

async fn overlapping(
    connection: &mut sqlx::PgConnection,
    professional_id: i32,
    start: NaiveDateTime,
    end: NaiveDateTime,
    exclude: Option<i32>,
) -> Result<Vec<Conflict>, Response> {
    sqlx::query_as::<_, Conflict>(
        "SELECT s.id, l.name AS location,
                to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo', 'DD/MM/YYYY HH24:MI') AS starts_at,
                to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo', 'DD/MM/YYYY HH24:MI') AS ends_at
         FROM shifts s JOIN locations l ON l.id = s.location_id
         WHERE s.professional_id = $1 AND s.id IS DISTINCT FROM $4
           AND s.ends_at > ($2::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND s.starts_at < ($3::timestamp AT TIME ZONE 'America/Sao_Paulo')
         ORDER BY s.starts_at, s.id",
    ).bind(professional_id).bind(start).bind(end).bind(exclude)
    .fetch_all(connection).await.map_err(database_error)
}

fn database_error(error: sqlx::Error) -> Response {
    if let Some(reason) = crate::timekeeping::protected_plan(&error) {
        return reason.into_response();
    }
    eprintln!("Falha ao cadastrar plantão: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível salvar o plantão.",
    )
        .into_response()
}

fn local_time(value: &str) -> Result<NaiveDateTime, (StatusCode, &'static str)> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M").map_err(|_| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Informe datas e horários válidos.",
        )
    })
}

pub async fn create(
    State(pool): State<PgPool>,
    Json(input): Json<NewShift>,
) -> Result<(StatusCode, Json<CreatedShift>), Response> {
    Ok((StatusCode::CREATED, save(&pool, None, input).await?))
}

pub async fn update(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
    Json(input): Json<NewShift>,
) -> Result<Json<CreatedShift>, Response> {
    save(&pool, Some(id), input).await
}

async fn save(
    pool: &PgPool,
    edit_id: Option<i32>,
    input: NewShift,
) -> Result<Json<CreatedShift>, Response> {
    let start = local_time(&input.starts_at).map_err(IntoResponse::into_response)?;
    let end = local_time(&input.ends_at).map_err(IntoResponse::into_response)?;
    if end <= start {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "O término precisa ser posterior ao início.",
        )
            .into_response());
    }

    let mut tx = pool.begin().await.map_err(database_error)?;
    // Serialize bookings for this professional before reading the current schedule.
    let invalid_catalog = (
        StatusCode::UNPROCESSABLE_ENTITY,
        "Selecione um profissional e um local cadastrados.",
    );
    sqlx::query("SELECT id FROM professionals WHERE id = $1 FOR NO KEY UPDATE")
        .bind(input.professional_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or_else(|| invalid_catalog.into_response())?;

    if let Some(id) = edit_id {
        let version: i32 =
            sqlx::query_scalar("SELECT version FROM shifts WHERE id = $1 FOR NO KEY UPDATE")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(database_error)?
                .ok_or_else(|| {
                    (StatusCode::NOT_FOUND, "Plantão não encontrado.").into_response()
                })?;
        if Some(version) != input.version {
            return Err((
                StatusCode::PRECONDITION_FAILED,
                "O plantão foi alterado. Reabra-o na escala atualizada.",
            )
                .into_response());
        }
    }
    let conflicts = overlapping(&mut tx, input.professional_id, start, end, edit_id).await?;
    if conflicts
        .iter()
        .any(|shift| !input.acknowledged_conflicts.contains(&shift.id))
    {
        return Err((StatusCode::CONFLICT, Json(conflicts)).into_response());
    }

    let query = if edit_id.is_some() {
        "UPDATE shifts s SET professional_id=p.id, location_id=l.id,
                coverage_by=CASE WHEN s.professional_id=p.id THEN s.coverage_by END,
                professional=p.name, location=l.name, version=s.version+1,
                starts_at=$3::timestamp AT TIME ZONE 'America/Sao_Paulo',
                ends_at=$4::timestamp AT TIME ZONE 'America/Sao_Paulo'
         FROM professionals p CROSS JOIN locations l
         WHERE p.id=$1 AND l.id=$2 AND s.id=$5 RETURNING s.id"
    } else {
        "INSERT INTO shifts (professional_id, location_id, professional, location, starts_at, ends_at)
         SELECT p.id, l.id, p.name, l.name, $3::timestamp AT TIME ZONE 'America/Sao_Paulo',
                $4::timestamp AT TIME ZONE 'America/Sao_Paulo'
         FROM professionals p CROSS JOIN locations l WHERE p.id = $1 AND l.id = $2 RETURNING id"
    };
    let mut statement = sqlx::query_scalar(query)
        .bind(input.professional_id)
        .bind(input.location_id)
        .bind(start)
        .bind(end);
    if let Some(id) = edit_id {
        statement = statement.bind(id);
    }
    let id = statement
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or_else(|| invalid_catalog.into_response())?;
    tx.commit().await.map_err(database_error)?;

    Ok(Json(CreatedShift { id }))
}

#[derive(Deserialize)]
pub struct CopyRequest {
    #[serde(default)]
    weekly: bool,
    dates: Vec<String>,
    version: i32,
    #[serde(default)]
    acknowledged: Vec<String>,
}

/// Two years of weekly repetitions. The panel applies the same limit.
const MAX_COPIES: usize = 104;

#[derive(Serialize)]
struct CopyWarning {
    key: String,
    message: String,
}

pub async fn duplicate(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
    Json(input): Json<CopyRequest>,
) -> Result<StatusCode, Response> {
    let invalid = || {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Escolha datas válidas, diferentes da data de início original.",
        )
            .into_response()
    };
    let mut dates = std::collections::BTreeSet::new();
    for value in input.dates {
        dates.insert(chrono::NaiveDate::parse_from_str(&value, "%Y-%m-%d").map_err(|_| invalid())?);
    }
    if dates.is_empty() {
        return Err(invalid());
    }
    if dates.len() > MAX_COPIES {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Crie no máximo 104 plantões por vez.",
        )
            .into_response());
    }
    let mut tx = pool.begin().await.map_err(database_error)?;
    let missing = || {
        (
            StatusCode::PRECONDITION_FAILED,
            "O plantão original mudou ou foi excluído. Reabra-o na escala atualizada.",
        )
            .into_response()
    };
    let professional: i32 = sqlx::query_scalar(
        "SELECT p.id FROM professionals p JOIN shifts s ON s.professional_id=p.id
         WHERE s.id=$1 FOR NO KEY UPDATE OF p",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or_else(missing)?;
    let (start, end, series): (NaiveDateTime, NaiveDateTime, Option<i32>) = sqlx::query_as(
        "SELECT starts_at AT TIME ZONE 'America/Sao_Paulo', ends_at AT TIME ZONE 'America/Sao_Paulo', weekly_series_id
         FROM shifts WHERE id=$1 AND professional_id=$2 AND version=$3 FOR SHARE"
    ).bind(id).bind(professional).bind(input.version).fetch_optional(&mut *tx)
        .await.map_err(database_error)?.ok_or_else(missing)?;
    if dates.contains(&start.date()) {
        return Err(invalid());
    }
    let target_series = if input.weekly {
        if dates
            .iter()
            .any(|d| *d <= start.date() || (*d - start.date()).num_days() % 7 != 0)
        {
            return Err(invalid());
        }
        let key = series.unwrap_or(id);
        sqlx::query("SELECT pg_advisory_xact_lock(5, $1)")
            .bind(key)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        if series.is_none() {
            sqlx::query("UPDATE shifts SET weekly_series_id=$1, version=version+1 WHERE id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
            // Joining a series changes nothing the professional agreed to: keep the confirmation.
            sqlx::query(
                "UPDATE shift_confirmations SET version=version+1 WHERE shift_id=$1 AND version=$2",
            )
            .bind(id)
            .bind(input.version)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
        Some(key)
    } else {
        None
    };
    let mut periods = Vec::new();
    let mut warnings = Vec::new();
    for date in dates {
        let from = date.and_time(start.time());
        let to = from.checked_add_signed(end - start).ok_or_else(invalid)?;
        for conflict in overlapping(&mut tx, professional, from, to, None).await? {
            warnings.push(CopyWarning {
                key: format!(
                    "{date}:{}:{}:{}",
                    conflict.id, conflict.starts_at, conflict.ends_at
                ),
                message: format!(
                    "Cópia de {} coincide com {} ({} até {}).",
                    date.format("%d/%m/%Y"),
                    conflict.location,
                    conflict.starts_at,
                    conflict.ends_at
                ),
            });
        }
        if let Some(&(previous, previous_end)) = periods.last()
            && from < previous_end
        {
            warnings.push(CopyWarning {
                key: format!("{previous}/{from}"),
                message: format!(
                    "As cópias de {} e {} se sobrepõem.",
                    NaiveDateTime::date(&previous).format("%d/%m/%Y"),
                    date.format("%d/%m/%Y")
                ),
            });
        }
        periods.push((from, to));
    }
    if warnings
        .iter()
        .any(|w| !input.acknowledged.contains(&w.key))
    {
        return Err((StatusCode::CONFLICT, Json(warnings)).into_response());
    }
    for (from, to) in periods {
        sqlx::query(
            "INSERT INTO shifts (professional_id,location_id,professional,location,weekly_series_id,starts_at,ends_at)
             SELECT professional_id,location_id,professional,location,$4,
                    $2::timestamp AT TIME ZONE 'America/Sao_Paulo', $3::timestamp AT TIME ZONE 'America/Sao_Paulo'
             FROM shifts WHERE id=$1"
        ).bind(id).bind(from).bind(to).bind(target_series).execute(&mut *tx).await.map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(StatusCode::CREATED)
}
