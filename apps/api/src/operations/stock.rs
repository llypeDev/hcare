use super::{Error, INVALID, db, text};
use crate::auth::CurrentUser;
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

const LIMIT: i32 = 1_000_000_000;

#[derive(Serialize, sqlx::FromRow)]
pub struct Item {
    id: i32,
    name: String,
    unit: String,
    minimum: i32,
    balance: i32,
    revision: i32,
    created_by: String,
    created_at: String,
}

pub async fn list(State(pool): State<PgPool>) -> Result<Json<Vec<Item>>, Error> {
    sqlx::query_as(
        "SELECT i.id,i.name,i.unit,i.minimum,i.balance,i.revision,u.name AS created_by,
        to_char(i.created_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS created_at
        FROM stock_items i JOIN users u ON u.id=i.created_by
        ORDER BY i.balance=0 DESC, i.balance<=i.minimum DESC,lower(i.name),i.id",
    )
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(db)
}

#[derive(Deserialize)]
pub struct NewItem {
    name: String,
    unit: String,
    minimum: i32,
    initial: i32,
}

pub async fn create(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<NewItem>,
) -> Result<StatusCode, Error> {
    if !matches!(
        input.unit.as_str(),
        "un" | "cx" | "pct" | "par" | "rolo" | "frasco" | "kit"
    ) || !(0..=LIMIT).contains(&input.minimum)
        || !(0..=LIMIT).contains(&input.initial)
    {
        return Err((
            INVALID,
            "Confira a unidade, o estoque mínimo e o saldo inicial.",
        ));
    }
    sqlx::query(
        "WITH item AS (
        INSERT INTO stock_items(name,unit,minimum,balance,created_by,revision)
        VALUES ($1,$2,$3,$4,$5,CASE WHEN $4>0 THEN 1 ELSE 0 END)
        RETURNING id,balance,revision,created_by
    ) INSERT INTO stock_movements (item_id,revision,delta,balance,reason,recorded_by)
        SELECT id,revision,balance,balance,'Saldo inicial',created_by FROM item WHERE balance>0",
    )
    .bind(text(&input.name, 120)?)
    .bind(input.unit)
    .bind(input.minimum)
    .bind(input.initial)
    .bind(user.id)
    .execute(&pool)
    .await
    .map_err(|e| {
        if e.as_database_error()
            .is_some_and(|e| e.is_unique_violation())
        {
            (
                StatusCode::CONFLICT,
                "Já existe um material com esse nome e unidade.",
            )
        } else {
            db(e)
        }
    })?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    In,
    Out,
}

#[derive(Deserialize)]
pub struct Adjustment {
    revision: i32,
    direction: Direction,
    quantity: i32,
    reason: String,
    location_id: Option<i32>,
}

pub async fn adjust(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Adjustment>,
) -> Result<StatusCode, Error> {
    if !(1..=LIMIT).contains(&input.quantity) {
        return Err((INVALID, "Informe uma quantidade inteira maior que zero."));
    }
    let delta = match input.direction {
        Direction::In => input.quantity,
        Direction::Out => -input.quantity,
    };
    // The revision and balance are checked again under the row lock. A failed
    // ledger insert rolls back the update as part of the same SQL statement.
    let result = sqlx::query(
        "WITH item AS (
        UPDATE stock_items SET balance=balance+$3,revision=revision+1
        WHERE id=$1 AND revision=$2 AND balance+$3 BETWEEN 0 AND $4
        RETURNING id,revision,balance
    ) INSERT INTO stock_movements(item_id,revision,delta,balance,reason,location_id,recorded_by)
        SELECT id,revision,$3,balance,$5,$6,$7 FROM item",
    )
    .bind(id)
    .bind(input.revision)
    .bind(delta)
    .bind(LIMIT)
    .bind(text(&input.reason, 180)?)
    .bind(input.location_id)
    .bind(user.id)
    .execute(&pool)
    .await
    .map_err(db)?;
    if result.rows_affected() == 0 {
        return Err((
            StatusCode::CONFLICT,
            "O saldo mudou ou a quantidade ultrapassa o limite disponível. Atualize a lista.",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Movement {
    revision: i32,
    delta: i32,
    balance: i32,
    reason: String,
    location: Option<String>,
    recorded_at: String,
    recorded_by: String,
}

pub async fn history(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
) -> Result<Json<Vec<Movement>>, Error> {
    sqlx::query_as(
        "SELECT m.revision,m.delta,m.balance,m.reason,l.name AS location,
        to_char(m.recorded_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS recorded_at,
        u.name AS recorded_by FROM stock_movements m JOIN users u ON u.id=m.recorded_by
        LEFT JOIN locations l ON l.id=m.location_id WHERE m.item_id=$1
        ORDER BY m.revision DESC LIMIT 100",
    )
    .bind(id)
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(db)
}
