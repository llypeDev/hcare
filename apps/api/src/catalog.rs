use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Catalog {
    Professionals,
    Locations,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Entry {
    id: i32,
    name: String,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    phone: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<String>,
}

#[derive(Deserialize)]
pub struct NewEntry {
    name: String,
    phone: Option<String>,
    role: Option<String>,
    address: Option<String>,
}

pub async fn list(
    State(pool): State<PgPool>,
    Path(kind): Path<Catalog>,
) -> Result<Json<Vec<Entry>>, StatusCode> {
    let query = match kind {
        Catalog::Professionals => {
            "SELECT id, name, phone, role FROM professionals ORDER BY lower(name), id"
        }
        Catalog::Locations => "SELECT id, name, address FROM locations ORDER BY lower(name), id",
    };
    sqlx::query_as(query)
        .fetch_all(&pool)
        .await
        .map(Json)
        .map_err(|error| {
            eprintln!("Falha ao carregar cadastros: {error}");
            StatusCode::SERVICE_UNAVAILABLE
        })
}

pub async fn create(
    State(pool): State<PgPool>,
    Path(kind): Path<Catalog>,
    Json(input): Json<NewEntry>,
) -> Result<(StatusCode, Json<Entry>), (StatusCode, &'static str)> {
    Ok((StatusCode::CREATED, save(&pool, kind, None, input).await?))
}

pub async fn update(
    State(pool): State<PgPool>,
    Path((kind, id)): Path<(Catalog, i32)>,
    Json(input): Json<NewEntry>,
) -> Result<Json<Entry>, (StatusCode, &'static str)> {
    save(&pool, kind, Some(id), input).await
}

fn optional_text(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

async fn save(
    pool: &PgPool,
    kind: Catalog,
    id: Option<i32>,
    input: NewEntry,
) -> Result<Json<Entry>, (StatusCode, &'static str)> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Informe um nome."));
    }
    let query = match (&kind, id) {
        (Catalog::Professionals, None) => {
            "INSERT INTO professionals (name, phone, role) VALUES ($1,$2,$3) RETURNING id,name,phone,role"
        }
        (Catalog::Professionals, Some(_)) => {
            "UPDATE professionals SET name=$1, phone=$2, role=$3 WHERE id=$4 RETURNING id,name,phone,role"
        }
        (Catalog::Locations, None) => {
            "INSERT INTO locations (name, address) VALUES ($1,$2) RETURNING id,name,address"
        }
        (Catalog::Locations, Some(_)) => {
            "UPDATE locations SET name=$1,address=$2 WHERE id=$3 RETURNING id,name,address"
        }
    };
    let statement = sqlx::query_as(query).bind(name);
    let mut statement = match kind {
        Catalog::Professionals => statement
            .bind(optional_text(&input.phone))
            .bind(optional_text(&input.role)),
        Catalog::Locations => statement.bind(optional_text(&input.address)),
    };
    if let Some(id) = id {
        statement = statement.bind(id);
    }
    let entry = statement
        .fetch_optional(pool)
        .await
        .map_err(|error| {
            eprintln!("Falha ao salvar cadastro: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Não foi possível salvar o cadastro.",
            )
        })?
        .ok_or((StatusCode::NOT_FOUND, "Cadastro não encontrado."))?;
    Ok(Json(entry))
}
