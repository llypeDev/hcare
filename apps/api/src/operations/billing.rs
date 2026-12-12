use super::{Error, INVALID, db, text};
use crate::auth::CurrentUser;
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

pub(super) fn date(input: &str) -> Result<NaiveDate, Error> {
    NaiveDate::parse_from_str(input, "%Y-%m-%d")
        .ok()
        .filter(|d| (1..=9999).contains(&d.year()) && d.to_string() == input)
        .ok_or((INVALID, "Informe uma data válida."))
}

#[derive(Deserialize)]
pub struct Filter {
    month: String,
    #[serde(default)]
    sandbox: bool,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Charge {
    reference: String,
    sandbox: bool,
    bank_payment_id: Option<String>,
    bank_status: Option<String>,
    bank_settled: bool,
    invoice_state: Option<String>,
    invoice_number: Option<String>,
    id: i32,
    payer: String,
    description: String,
    location: Option<String>,
    due_on: String,
    cents: i64,
    state: String,
    created_at: String,
    created_by: String,
    closed_at: Option<String>,
    closed_by: Option<String>,
    received_on: Option<String>,
    cancellation: Option<String>,
}

pub async fn list(
    State(pool): State<PgPool>,
    Query(filter): Query<Filter>,
) -> Result<Json<Vec<Charge>>, Error> {
    let month = date(&format!("{}-01", filter.month))?;
    sqlx::query_as(
        "SELECT c.id,c.payer,c.description,l.name AS location,c.cents,c.sandbox,
           'hc-' || c.request_id AS reference,c.bank_payment_id,c.bank_status,c.bank_settled,
           n.state AS invoice_state,n.number AS invoice_number,
           to_char(c.due_on,'YYYY-MM-DD') AS due_on,
           CASE WHEN c.received_on IS NOT NULL THEN 'paid'
                WHEN c.cancellation IS NOT NULL THEN 'cancelled'
                WHEN c.due_on < (now() AT TIME ZONE 'America/Sao_Paulo')::date THEN 'overdue'
                ELSE 'open' END AS state,
           to_char(c.created_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS created_at,
           u.name AS created_by,v.name AS closed_by,
           to_char(c.closed_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS closed_at,
           to_char(c.received_on,'YYYY-MM-DD') AS received_on,c.cancellation
         FROM charges c JOIN users u ON u.id=c.created_by LEFT JOIN users v ON v.id=c.closed_by
         LEFT JOIN locations l ON l.id=c.location_id
         LEFT JOIN service_invoices n ON n.charge_id=c.id
         WHERE c.sandbox=$2 AND due_on >= $1 AND due_on < ($1::date + interval '1 month')::date
         ORDER BY c.closed_at IS NOT NULL,c.due_on,c.id"
    ).bind(month).bind(filter.sandbox).fetch_all(&pool).await.map(Json).map_err(db)
}

#[derive(Deserialize)]
pub struct NewCharge {
    #[serde(default)]
    sandbox: bool,
    request_id: String,
    payer: String,
    description: String,
    location_id: Option<i32>,
    due_on: String,
    cents: i64,
}

pub async fn create(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<NewCharge>,
) -> Result<StatusCode, Error> {
    if !(1..=99_999_999_999).contains(&input.cents) {
        return Err((
            INVALID,
            "O valor deve estar entre R$ 0,01 e R$ 999.999.999,99.",
        ));
    }
    if input.request_id.len() != 32 || !input.request_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err((
            INVALID,
            "Identificador do lançamento inválido. Reabra o formulário.",
        ));
    }
    let result = sqlx::query(
        "INSERT INTO charges (request_id,payer,description,location_id,due_on,cents,created_by,sandbox)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT (request_id) DO NOTHING",
    )
    .bind(input.request_id)
    .bind(text(&input.payer, 120)?)
    .bind(text(&input.description, 180)?)
    .bind(input.location_id)
    .bind(date(&input.due_on)?)
    .bind(input.cents)
    .bind(user.id)
    .bind(input.sandbox)
    .execute(&pool)
    .await
    .map_err(db)?;
    if result.rows_affected() == 0 {
        return Err((
            StatusCode::CONFLICT,
            "Esta cobrança já foi lançada. Atualize a lista.",
        ));
    }
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Close {
    Receive { received_on: String },
    Cancel { reason: String },
}

pub async fn close(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Close>,
) -> Result<StatusCode, Error> {
    let (paid, reason) = match &input {
        Close::Receive { received_on } => (Some(date(received_on)?), None),
        Close::Cancel { reason } => (None, Some(text(reason, 180)?)),
    };
    let mut tx = pool.begin().await.map_err(db)?;
    if let Some(day) = paid {
        let future: bool =
            sqlx::query_scalar("SELECT $1::date > (now() AT TIME ZONE 'America/Sao_Paulo')::date")
                .bind(day)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if future {
            return Err((INVALID, "A data de recebimento não pode ser futura."));
        }
    }
    // Serialize cancellation against a fiscal submission and bank reconciliation.
    sqlx::query("SELECT id FROM charges WHERE id=$1 FOR UPDATE")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let result = sqlx::query(
        "UPDATE charges SET closed_at=clock_timestamp(),closed_by=$2,
        received_on=$3,cancellation=$4 WHERE id=$1 AND closed_at IS NULL
        AND bank_payment_id IS NULL
        AND ($4::text IS NULL OR NOT EXISTS (
          SELECT 1 FROM service_invoices WHERE charge_id=$1 AND state NOT IN ('draft','cancelled','error')
        ))",
    )
    .bind(id)
    .bind(user.id)
    .bind(paid)
    .bind(reason)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    if result.rows_affected() == 0 {
        return Err((
            StatusCode::CONFLICT,
            "Cobrança encerrada, vinculada ao banco ou com nota em processamento. Atualize a lista.",
        ));
    }
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}
