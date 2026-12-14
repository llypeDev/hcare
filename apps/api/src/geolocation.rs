use crate::{auth::CurrentUser, timekeeping::worker_id};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use sqlx::PgPool;

type Error = (StatusCode, &'static str);
const EXPIRED: Error = (
    StatusCode::PRECONDITION_FAILED,
    "Verificação encerrada ou local alterado. O ponto continua registrado.",
);

fn db(error: sqlx::Error) -> Error {
    eprintln!("Falha na conferência de localização: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível conferir a localização.",
    )
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "lowercase", deny_unknown_fields)]
pub enum Reading {
    Located {
        latitude: f64,
        longitude: f64,
        accuracy: f64,
    },
    Denied,
    Unavailable,
}

/// Great-circle distance in metres between two latitude and longitude pairs.
pub(crate) fn distance(site: (f64, f64), point: (f64, f64)) -> f64 {
    let lat = (site.0 - point.0).to_radians();
    let lon = (site.1 - point.1).to_radians();
    let a = (lat / 2.0).sin().powi(2)
        + site.0.to_radians().cos() * point.0.to_radians().cos() * (lon / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * a.clamp(0.0, 1.0).sqrt().asin()
}

// Compare the entire accuracy circle to the radius. A boundary crossing is inconclusive.
fn classify(site: (f64, f64), point: (f64, f64), radius: f64, accuracy: f64) -> &'static str {
    let distance = distance(site, point);
    if distance + accuracy <= radius {
        "inside"
    } else if distance - accuracy > radius {
        "outside"
    } else {
        "uncertain"
    }
}

pub async fn check(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(reading): Json<Reading>,
) -> Result<StatusCode, Error> {
    let professional = worker_id(&pool, &user).await?;
    let mut tx = pool.begin().await.map_err(db)?;
    let (lat, lon, radius): (f64, f64, i32) = sqlx::query_as(
        "SELECT l.latitude,l.longitude,c.radius_m FROM punch_checks c
         JOIN work_periods w ON w.id=c.period_id JOIN shifts s ON s.id=w.shift_id
         JOIN locations l ON l.id=s.location_id
         WHERE c.id=$1 AND w.professional_id=$2 AND w.recorded_by=$3 AND w.manual_reason IS NULL
           AND c.outcome IS NULL AND w.voided_at IS NULL AND c.expires_at>clock_timestamp()
           AND l.geo_version=c.geo_version AND l.radius_m IS NOT NULL
         FOR UPDATE OF c FOR SHARE OF w,l",
    )
    .bind(id)
    .bind(professional)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(EXPIRED)?;
    let (outcome, precision) = match reading {
        Reading::Denied => ("denied", None),
        Reading::Unavailable => ("unavailable", None),
        Reading::Located {
            latitude,
            longitude,
            accuracy,
        } => {
            if !(-90.0..=90.0).contains(&latitude)
                || !(-180.0..=180.0).contains(&longitude)
                || !(0.0..=40_100_000.0).contains(&accuracy)
            {
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Coordenadas ou precisão inválidas.",
                ));
            }
            (
                classify((lat, lon), (latitude, longitude), radius.into(), accuracy),
                Some(accuracy.ceil() as i32),
            )
        }
    };
    // Only the comparison and reported precision leave the request handler.
    sqlx::query(
        "UPDATE punch_checks SET outcome=$2,accuracy_m=$3,checked_at=clock_timestamp()
                  WHERE id=$1 AND outcome IS NULL AND expires_at>clock_timestamp() RETURNING id",
    )
    .bind(id)
    .bind(outcome)
    .bind(precision)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(EXPIRED)?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[test]
fn accuracy_and_longitude_boundaries() {
    let site = (-23.55, -46.63);
    assert_eq!(classify(site, site, 100.0, 5.0), "inside");
    assert_eq!(classify(site, site, 100.0, 150.0), "uncertain");
    assert_eq!(classify(site, (-23.551, -46.63), 100.0, 25.0), "uncertain");
    assert_eq!(classify(site, (-23.56, -46.63), 100.0, 10.0), "outside");
    assert_eq!(
        classify((0.0, 179.9999), (0.0, -179.9999), 100.0, 5.0),
        "inside"
    );
}
