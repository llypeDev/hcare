use axum::{
    Extension, Json,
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
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    latitude: Option<f64>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    longitude: Option<f64>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    radius_m: Option<i32>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    late_minutes: Option<i32>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    absence_minutes: Option<i32>,
}

#[derive(Deserialize)]
pub struct NewEntry {
    name: String,
    phone: Option<String>,
    role: Option<String>,
    address: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    radius_m: Option<i32>,
    late_minutes: Option<i32>,
    absence_minutes: Option<i32>,
    #[serde(default)]
    clear_geofence: bool,
}

pub async fn list(
    State(pool): State<PgPool>,
    Extension(user): Extension<crate::auth::CurrentUser>,
    Path(kind): Path<Catalog>,
) -> Result<Json<Vec<Entry>>, StatusCode> {
    let query = match kind {
        Catalog::Professionals => {
            "SELECT id, name, phone, role FROM professionals ORDER BY lower(name), id"
        }
        Catalog::Locations if user.role == "coordenacao" => {
            "SELECT id,name,address,latitude,longitude,radius_m,late_minutes,absence_minutes
             FROM locations ORDER BY lower(name), id"
        }
        Catalog::Locations => {
            "SELECT id,name,address,late_minutes,absence_minutes FROM locations ORDER BY lower(name), id"
        }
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
    let change_geo = input.clear_geofence
        || input.latitude.is_some()
        || input.longitude.is_some()
        || input.radius_m.is_some();
    if matches!(kind, Catalog::Locations) {
        if change_geo
            && !match (input.latitude, input.longitude, input.radius_m) {
                (None, None, None) => input.clear_geofence,
                (Some(lat), Some(lon), Some(radius)) => {
                    !input.clear_geofence
                        && (-90.0..=90.0).contains(&lat)
                        && (-180.0..=180.0).contains(&lon)
                        && (1..=10000).contains(&radius)
                }
                _ => false,
            }
        {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "Confira latitude, longitude e raio de 1 a 10.000 metros.",
            ));
        }
        match (input.late_minutes, input.absence_minutes) {
            (None, None) => (),
            (Some(late), Some(absence)) if late >= 1 && late < absence && absence <= 1440 => (),
            _ => {
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "O segundo alerta deve vir após o primeiro, entre 1 e 1.440 minutos.",
                ));
            }
        }
    }
    let query = match (&kind, id) {
        (Catalog::Professionals, None) => {
            "INSERT INTO professionals (name, phone, role) VALUES ($1,$2,$3) RETURNING id,name,phone,role"
        }
        (Catalog::Professionals, Some(_)) => {
            "UPDATE professionals SET name=$1, phone=$2, role=$3 WHERE id=$4 RETURNING id,name,phone,role"
        }
        (Catalog::Locations, None) => {
            "INSERT INTO locations (name,address,latitude,longitude,radius_m,late_minutes,absence_minutes)
             VALUES ($1,$2,$3,$4,$5,coalesce($6,10),coalesce($7,60))
             RETURNING id,name,address,latitude,longitude,radius_m,late_minutes,absence_minutes"
        }
        (Catalog::Locations, Some(_)) => {
            "UPDATE locations SET name=$1,address=$2,
               latitude=CASE WHEN $8 THEN $3 ELSE latitude END,
               longitude=CASE WHEN $8 THEN $4 ELSE longitude END,
               radius_m=CASE WHEN $8 THEN $5 ELSE radius_m END,
               late_minutes=coalesce($6,late_minutes), absence_minutes=coalesce($7,absence_minutes),
               geo_version=geo_version+CASE WHEN $8 AND (latitude,longitude,radius_m)
                   IS DISTINCT FROM ($3,$4,$5) THEN 1 ELSE 0 END
             WHERE id=$9 RETURNING id,name,address,latitude,longitude,radius_m,late_minutes,absence_minutes"
        }
    };
    let statement = sqlx::query_as(query).bind(name);
    let mut statement = match kind {
        Catalog::Professionals => statement
            .bind(optional_text(&input.phone))
            .bind(optional_text(&input.role)),
        Catalog::Locations => {
            let statement = statement
                .bind(optional_text(&input.address))
                .bind(input.latitude)
                .bind(input.longitude)
                .bind(input.radius_m)
                .bind(input.late_minutes)
                .bind(input.absence_minutes);
            if id.is_some() {
                statement.bind(change_geo)
            } else {
                statement
            }
        }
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
