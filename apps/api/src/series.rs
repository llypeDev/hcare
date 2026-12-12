use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

#[derive(Deserialize)]
pub struct Changes {
    version: i32,
    professional_id: i32,
    location_id: i32,
    starts_at: String,
    ends_at: String,
    confirmation: Option<Preview>,
}

#[derive(Deserialize, Serialize, PartialEq)]
pub struct Preview {
    members: Vec<(i32, i32)>,
    conflicts: Vec<String>,
}

type Error = (StatusCode, &'static str);

async fn lock_series(
    tx: &mut sqlx::PgConnection,
    id: i32,
    version: i32,
) -> Result<(i32, NaiveDate), Error> {
    let stale = (
        StatusCode::PRECONDITION_FAILED,
        "O plantão de referência mudou. Reabra-o na escala atualizada.",
    );
    let series: i32 = sqlx::query_scalar(
        "SELECT weekly_series_id FROM shifts WHERE id=$1 AND weekly_series_id IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(stale)?;
    sqlx::query("SELECT pg_advisory_xact_lock(5, $1)")
        .bind(series)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let origin = sqlx::query_scalar(
        "SELECT (starts_at AT TIME ZONE 'America/Sao_Paulo')::date
        FROM shifts WHERE id=$1 AND version=$2 AND weekly_series_id=$3 FOR SHARE",
    )
    .bind(id)
    .bind(version)
    .bind(series)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(stale)?;
    Ok((series, origin))
}

#[derive(Serialize, Deserialize, PartialEq, sqlx::FromRow)]
pub struct RemovalItem {
    id: i32,
    version: i32,
    professional: String,
    location: String,
    starts_at: String,
    ends_at: String,
}

#[derive(Deserialize)]
pub struct Removal {
    version: i32,
    confirmation: Option<Vec<RemovalItem>>,
}

pub async fn remove(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
    Json(input): Json<Removal>,
) -> Result<(StatusCode, Json<Vec<RemovalItem>>), Error> {
    let mut tx = pool.begin().await.map_err(db)?;
    let (series, _) = lock_series(&mut tx, id, input.version).await?;
    let items: Vec<RemovalItem> = sqlx::query_as(
        r#"SELECT s.id,s.version,p.name AS professional,l.name AS location,
           to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo','YYYY-MM-DD"T"HH24:MI') AS starts_at,
           to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo','YYYY-MM-DD"T"HH24:MI') AS ends_at
           FROM shifts s JOIN professionals p ON p.id=s.professional_id JOIN locations l ON l.id=s.location_id
           WHERE s.weekly_series_id=$1 AND s.starts_at > clock_timestamp() ORDER BY s.starts_at,s.id FOR UPDATE OF s"#)
        .bind(series).fetch_all(&mut *tx).await.map_err(db)?;
    if items.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Esta série não tem plantões futuros.",
        ));
    }
    if input.confirmation.as_ref() != Some(&items) {
        tx.rollback().await.map_err(db)?;
        return Ok((StatusCode::CONFLICT, Json(items)));
    }
    let ids: Vec<_> = items.iter().map(|item| item.id).collect();
    let deleted = sqlx::query("DELETE FROM shifts WHERE weekly_series_id=$1 AND id=ANY($2) AND starts_at > clock_timestamp()")
        .bind(series).bind(&ids).execute(&mut *tx).await.map_err(db)?;
    if deleted.rows_affected() != ids.len() as u64 {
        return Err((
            StatusCode::PRECONDITION_FAILED,
            "Um dos plantões já começou. Reabra a prévia para conferir a escala.",
        ));
    }
    tx.commit().await.map_err(db)?;
    Ok((StatusCode::OK, Json(items)))
}

fn db(error: sqlx::Error) -> Error {
    if let Some(reason) = crate::timekeeping::protected_plan(&error) {
        return reason;
    }
    eprintln!("Falha na edição da série: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível atualizar a série. Tente novamente.",
    )
}

pub async fn update(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
    Json(input): Json<Changes>,
) -> Result<(StatusCode, Json<Preview>), Error> {
    let parse = |s: &str| {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").map_err(|_| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Informe datas e horários válidos.",
            )
        })
    };
    let start = parse(&input.starts_at)?;
    let end = parse(&input.ends_at)?;
    if end <= start {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "O término precisa ser posterior ao início.",
        ));
    }
    let mut tx = pool.begin().await.map_err(db)?;
    let catalog_error = (
        StatusCode::UNPROCESSABLE_ENTITY,
        "Confira o profissional e o local selecionados.",
    );
    sqlx::query("SELECT id FROM professionals WHERE id=$1 FOR NO KEY UPDATE")
        .bind(input.professional_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(catalog_error)?;
    let (series, origin) = lock_series(&mut tx, id, input.version).await?;
    let members: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT id,version FROM shifts
        WHERE weekly_series_id=$1 AND starts_at > clock_timestamp() ORDER BY id FOR UPDATE",
    )
    .bind(series)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    if members.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Esta série não tem plantões futuros.",
        ));
    }
    let ids: Vec<i32> = members.iter().map(|m| m.0).collect();
    // Apply the proposed state inside this transaction so conflict checks see all moved shifts together.
    let updated = sqlx::query(
        "UPDATE shifts s SET professional_id=p.id, professional=p.name, location_id=l.id, location=l.name,
           coverage_by=CASE WHEN s.professional_id=p.id THEN s.coverage_by END,
           starts_at=(((s.starts_at AT TIME ZONE 'America/Sao_Paulo')::date + $4::int) + $5::time) AT TIME ZONE 'America/Sao_Paulo',
           ends_at=(((s.starts_at AT TIME ZONE 'America/Sao_Paulo')::date + $6::int) + $7::time) AT TIME ZONE 'America/Sao_Paulo',
           version=s.version+1 FROM professionals p CROSS JOIN locations l
         WHERE s.id=ANY($1) AND p.id=$2 AND l.id=$3 AND s.starts_at > clock_timestamp()")
        .bind(&ids).bind(input.professional_id).bind(input.location_id)
        .bind((start.date()-origin).num_days() as i32).bind(start.time())
        .bind((end.date()-origin).num_days() as i32).bind(end.time()).execute(&mut *tx).await.map_err(db)?;
    if updated.rows_affected() != ids.len() as u64 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "A escala ou o cadastro mudou. Confira os dados e tente novamente.",
        ));
    }
    let past: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM shifts WHERE id=ANY($1) AND starts_at <= clock_timestamp())",
    )
    .bind(&ids)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if past {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "A alteração colocaria um plantão no passado.",
        ));
    }
    let conflicts: Vec<String> = sqlx::query_scalar(
        "SELECT format('Plantão #%s coincide com #%s em %s (%s até %s).', s.id,c.id,l.name,
             to_char(c.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI'),
             to_char(c.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI'))
         FROM shifts s JOIN shifts c ON c.professional_id=s.professional_id AND c.id<>s.id
           AND c.starts_at<s.ends_at AND c.ends_at>s.starts_at
         JOIN locations l ON l.id=c.location_id
         WHERE s.id=ANY($1) AND (c.id<>ALL($1) OR c.id>s.id) ORDER BY s.id,c.id",
    )
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let preview = Preview { members, conflicts };
    if input.confirmation.as_ref() == Some(&preview) {
        tx.commit().await.map_err(db)?;
        Ok((StatusCode::OK, Json(preview)))
    } else {
        tx.rollback().await.map_err(db)?;
        Ok((StatusCode::CONFLICT, Json(preview)))
    }
}
