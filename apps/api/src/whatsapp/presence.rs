//! Presence by WhatsApp. The professional answers a request with a photo and a location.
//! Inside the location's radius the entry is recorded at once. Anything else waits for
//! coordination. Only the unofficial provider carries this flow: it needs free text and
//! incoming media, which the official one handles through templates and a media API.
use super::{Error, PENDING, Provider, Submission, client, phone, wppconnect::Gateway};
use crate::auth::{CurrentUser, Level};
use crate::geolocation::distance;
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
};
use chrono::NaiveDate;
use image::{ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder, imageops::FilterType};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use std::time::Duration;

const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const STALE: Error = (
    StatusCode::PRECONDITION_FAILED,
    "O plantão ou o pedido mudou. Atualize a tela.",
);

fn db(error: sqlx::Error) -> Error {
    eprintln!("Falha no registro de presença: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível consultar ou registrar a presença.",
    )
}

/// The evidence is personal data. Reading it takes the same level as acting on it.
fn coordination(user: &CurrentUser) -> Result<(), Error> {
    if user.level("ponto") == Level::Write {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "Você não tem acesso a esta área."))
    }
}

fn gateway() -> Result<Gateway, Error> {
    if Provider::configured()? != Provider::Wppconnect {
        return Err((
            INVALID,
            "O pedido de presença usa o provedor WPPConnect. Confira a página WhatsApp.",
        ));
    }
    Gateway::configured()
}

fn request_text(start: &str, end: &str) -> String {
    format!(
        "*Homecare — registro de presença*\n\nPlantão de {start} até {end} (horário de São Paulo).\n\nPara registrar sua entrada, envie nesta conversa:\n1. Uma *foto* sua no local do atendimento\n2. Sua *localização em tempo real* (clipe ou + → Localização → *Localização em tempo real*, 15 minutos)\n\nA foto e a localização ficam registradas no plantão para conferência."
    )
}

enum Sent {
    Accepted,
    Failed,
    Unknown,
}

/// Reserves the request, then sends it. Returns `None` when the shift cannot receive one.
async fn send_request(
    pool: &PgPool,
    gateway: &Gateway,
    client: &reqwest::Client,
    shift: i32,
    version: i32,
    user: Option<i32>,
) -> Result<Option<Sent>, sqlx::Error> {
    let found: Option<(i32, Option<String>, String, String)> = sqlx::query_as(
        "SELECT s.professional_id, p.phone,
            to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI'),
            to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI')
         FROM shifts s JOIN professionals p ON p.id=s.professional_id
         WHERE s.id=$1 AND s.version=$2 AND s.ends_at>clock_timestamp()
           AND NOT EXISTS (SELECT 1 FROM coverage_queue q WHERE q.id=s.id)",
    )
    .bind(shift)
    .bind(version)
    .fetch_optional(pool)
    .await?;
    let Some((professional, raw, start, end)) = found else {
        return Ok(None);
    };
    let Some(recipient) = raw.as_deref().and_then(phone) else {
        return Ok(None);
    };
    // The automatic sender may race another instance. Only one row survives.
    let id: Option<i32> = sqlx::query_scalar(
        "INSERT INTO presence_requests(shift_id,version,professional_id,recipient,origin,requested_by)
         VALUES ($1,$2,$3,$4,CASE WHEN $5::integer IS NULL THEN 'auto' ELSE 'manual' END,$5)
         ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(shift)
    .bind(version)
    .bind(professional)
    .bind(&recipient)
    .bind(user)
    .fetch_optional(pool)
    .await?;
    let Some(id) = id else {
        return Ok(None);
    };
    let (delivery, message, wa_id, sent) =
        match gateway.send(client, &recipient, &request_text(&start, &end)).await {
            Submission::Accepted { message, wa_id } => ("sent", Some(message), wa_id, Sent::Accepted),
            Submission::Unknown => ("pending", None, None, Sent::Unknown),
            _ => ("failed", None, None, Sent::Failed),
        };
    sqlx::query(
        "UPDATE presence_requests SET message_id=$2,wa_id=$3,
            delivery=CASE WHEN delivery='pending' THEN $4 ELSE delivery END WHERE id=$1",
    )
    .bind(id)
    .bind(message)
    .bind(wa_id)
    .bind(delivery)
    .execute(pool)
    .await?;
    Ok(Some(sent))
}

#[derive(Deserialize)]
pub struct Ask {
    version: i32,
    authorized: bool,
}

pub async fn request(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(shift): Path<i32>,
    Json(input): Json<Ask>,
) -> Result<StatusCode, Error> {
    coordination(&user)?;
    if !input.authorized {
        return Err((
            INVALID,
            "Confira a autorização do profissional para receber a mensagem.",
        ));
    }
    let gateway = gateway()?;
    let sent = send_request(&pool, &gateway, &client()?, shift, input.version, Some(user.id))
        .await
        .map_err(db)?;
    match sent {
        Some(Sent::Accepted) => Ok(StatusCode::ACCEPTED),
        Some(Sent::Failed) => Err((
            StatusCode::BAD_GATEWAY,
            "O WhatsApp não aceitou o envio. Confira a conexão do número e o telefone do profissional.",
        )),
        Some(Sent::Unknown) => Err((
            StatusCode::BAD_GATEWAY,
            "O WhatsApp ainda não confirmou o envio. O pedido permanece aberto.",
        )),
        None => Err((
            StatusCode::CONFLICT,
            "O plantão mudou, terminou, aguarda cobertura ou o profissional está sem telefone válido.",
        )),
    }
}

pub(super) async fn update_delivery(
    pool: &PgPool,
    message: &str,
    state: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE presence_requests SET delivery=$2 WHERE message_id=$1
         AND (delivery IN ('pending','sent') OR (delivery='delivered' AND $2='delivered'))",
    )
    .bind(message)
    .bind(state)
    .execute(pool)
    .await?;
    Ok(())
}

// Start only from the HTTP server, like the attendance alerts.
pub fn start(pool: PgPool) {
    tokio::spawn(async move {
        loop {
            if let Err(error) = crate::integrations::whatsapp_scope(&pool, send_due(&pool)).await {
                eprintln!("Falha ao solicitar presenças: {error}");
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
}

/// Shifts that began in the last half hour, after the activation, with nobody in yet.
async fn due(pool: &PgPool) -> Result<Vec<(i32, i32)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT s.id,s.version FROM shifts s JOIN professionals p ON p.id=s.professional_id
         CROSS JOIN presence_settings c
         WHERE c.singleton AND s.starts_at>=c.auto_enabled_at
           AND s.starts_at<=now() AND s.starts_at>now()-interval '30 minutes' AND s.ends_at>now()
           AND p.phone IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM coverage_queue q WHERE q.id=s.id)
           AND NOT EXISTS (SELECT 1 FROM presence_requests r WHERE r.shift_id=s.id AND r.version=s.version)
           AND NOT EXISTS (SELECT 1 FROM work_periods w WHERE w.shift_id=s.id AND w.voided_at IS NULL)
         ORDER BY s.starts_at,s.id LIMIT 20",
    )
    .fetch_all(pool)
    .await
}

async fn send_due(pool: &PgPool) -> Result<(), sqlx::Error> {
    let due = due(pool).await?;
    if due.is_empty() {
        return Ok(());
    }
    let (Ok(gateway), Ok(client)) = (gateway(), client()) else {
        return Ok(());
    };
    for (shift, version) in due {
        send_request(pool, &gateway, &client, shift, version, None).await?;
    }
    Ok(())
}

enum Place {
    /// Shared in real time: WhatsApp reads it from the device and offers no way to edit it.
    Live(f64, f64),
    /// A pin the sender may have dragged anywhere on the map. Never evidence.
    Pinned,
    /// A live share that has not reported a position yet.
    Unfixed,
}

/// Only a live location counts. A typed link or a chosen pin proves nothing.
fn place(event: &Value) -> Option<Place> {
    let kind = event["type"].as_str()?;
    if kind != "location" && kind != "live_location" {
        return None;
    }
    if kind == "location" && event["isLive"] != true {
        return Some(Place::Pinned);
    }
    let number = |value: &Value| value.as_f64().or_else(|| value.as_str()?.trim().parse().ok());
    Some(match (number(&event["lat"]), number(&event["lng"])) {
        (Some(lat), Some(lng)) if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lng) => {
            Place::Live(lat, lng)
        }
        _ => Place::Unfixed,
    })
}

const LIVE_ONLY: &str = "Para confirmar a presença, envie a *localização em tempo real*: clipe ou + → Localização → *Localização em tempo real* (15 minutos). A localização fixa não é aceita.";

fn leaving(event: &Value) -> bool {
    let text = event["body"].as_str().unwrap_or_default().trim().to_lowercase();
    matches!(
        text.trim_end_matches(['.', '!']),
        "saída" | "saida" | "sair" | "registrar saída" | "registrar saida"
    )
}

/// A phone photo, bounded and re-encoded so nothing but pixels is stored.
fn compact_photo(data: Vec<u8>) -> Option<Vec<u8>> {
    let mut reader = ImageReader::with_format(std::io::Cursor::new(data), ImageFormat::Jpeg);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let image = if image.width().max(image.height()) > 1280 {
        image.resize(1280, 1280, FilterType::Triangle)
    } else {
        image
    };
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 78)
        .encode_image(&image.to_rgb8())
        .ok()?;
    (bytes.len() <= 1_048_576).then_some(bytes)
}

/// Handles the messages that belong to this flow. `false` leaves the message to others.
pub(super) async fn incoming(
    pool: &PgPool,
    gateway: &Gateway,
    event: &Value,
) -> Result<bool, sqlx::Error> {
    let kind = event["type"].as_str().unwrap_or_default();
    let place = place(event);
    let exit = kind == "chat" && leaving(event);
    if kind != "image" && place.is_none() && !exit {
        return Ok(false);
    }
    // A live share repeats its position every few seconds. Only a request still
    // missing a location has any use for the repeats.
    let update = event["update"] == true;
    if matches!(place, Some(Place::Unfixed)) {
        return Ok(true);
    }
    if update {
        let wanted: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM presence_requests r JOIN shifts s ON s.id=r.shift_id
             WHERE r.outcome IS NULL AND r.located_at IS NULL AND s.ends_at>clock_timestamp())",
        )
        .fetch_one(pool)
        .await?;
        if !wanted {
            return Ok(true);
        }
    }
    let Ok(client) = client() else {
        return Ok(true);
    };
    let sender = gateway.sender(&client, event).await;
    let Some(reply_to) = sender.first().cloned() else {
        return Ok(true);
    };
    let reply = if exit {
        leave(pool, &sender).await?
    } else {
        let open: Option<i32> = sqlx::query_scalar(
            "SELECT r.id FROM presence_requests r
             JOIN shifts s ON s.id=r.shift_id AND s.version=r.version
             WHERE (r.recipient=ANY($1) OR r.wa_id=ANY($1)) AND r.outcome IS NULL AND r.delivery<>'failed'
               AND s.ends_at>clock_timestamp() ORDER BY r.id DESC LIMIT 1",
        )
        .bind(&sender)
        .fetch_optional(pool)
        .await?;
        // Photos and pins from anyone without an open request are not ours to keep.
        eprintln!(
            "WhatsApp: pedido de presença aberto {} para o remetente.",
            if open.is_some() { "encontrado" } else { "não encontrado" }
        );
        let Some(id) = open else {
            return Ok(true);
        };
        if let Some(Place::Pinned) = place {
            Some(LIVE_ONLY.to_owned())
        } else if let Some(Place::Live(latitude, longitude)) = place {
            // A repeat never replaces the position the request already has.
            let stored = sqlx::query(
                "UPDATE presence_requests SET latitude=$2,longitude=$3,located_at=clock_timestamp()
                 WHERE id=$1 AND outcome IS NULL AND ($4 OR located_at IS NULL)",
            )
            .bind(id)
            .bind(latitude)
            .bind(longitude)
            .bind(!update)
            .execute(pool)
            .await?
            .rows_affected();
            if stored == 0 {
                return Ok(true);
            }
            Some(evaluate(pool, id).await?)
        } else {
            let photo = match event["id"].as_str() {
                Some(message) => gateway.media(&client, message).await.and_then(compact_photo),
                None => None,
            };
            match photo {
                Some(photo) => {
                    sqlx::query(
                        "UPDATE presence_requests SET photo=$2,photo_at=clock_timestamp()
                         WHERE id=$1 AND outcome IS NULL",
                    )
                    .bind(id)
                    .bind(photo)
                    .execute(pool)
                    .await?;
                    Some(evaluate(pool, id).await?)
                }
                None => Some("Não consegui ler a foto. Envie a foto novamente, como imagem.".to_owned()),
            }
        }
    };
    if let Some(text) = reply {
        // The record is already saved. A lost acknowledgement changes nothing.
        gateway.send(&client, &reply_to, &text).await;
    }
    Ok(true)
}

async fn leave(pool: &PgPool, sender: &[String]) -> Result<Option<String>, sqlx::Error> {
    let at: Option<String> = sqlx::query_scalar(
        "UPDATE work_periods w SET exited_at=date_trunc('second',clock_timestamp())
         WHERE w.id=(SELECT r.period_id FROM presence_requests r
                     WHERE (r.recipient=ANY($1) OR r.wa_id=ANY($1)) AND r.period_id IS NOT NULL
                     ORDER BY r.id DESC LIMIT 1)
           AND w.voided_at IS NULL AND w.exited_at IS NULL
           AND (w.paused_at IS NULL OR w.resumed_at IS NOT NULL)
           AND date_trunc('second',clock_timestamp())>coalesce(w.resumed_at,w.entered_at)
         RETURNING to_char(w.exited_at AT TIME ZONE 'America/Sao_Paulo','HH24:MI')",
    )
    .bind(sender)
    .fetch_optional(pool)
    .await?;
    Ok(at.map(|at| format!("Saída registrada às {at}. Bom descanso!")))
}

/// Locks like the punch does and opens a period, or reuses the one the professional
/// already opened in the app. `None` means something else occupies the shift or person.
async fn enter(
    conn: &mut PgConnection,
    shift: i32,
    version: i32,
    professional: i32,
    request: i32,
) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query("SELECT id FROM professionals WHERE id=$1 FOR NO KEY UPDATE")
        .bind(professional)
        .fetch_optional(&mut *conn)
        .await?;
    let assigned: Option<i32> =
        sqlx::query_scalar("SELECT professional_id FROM shifts WHERE id=$1 AND version=$2 FOR UPDATE")
            .bind(shift)
            .bind(version)
            .fetch_optional(&mut *conn)
            .await?;
    if assigned != Some(professional) {
        return Ok(None);
    }
    let open: Option<(i32, i32, i32)> = sqlx::query_as(
        "SELECT id,shift_id,professional_id FROM work_periods
         WHERE (professional_id=$1 OR shift_id=$2) AND voided_at IS NULL AND exited_at IS NULL LIMIT 1",
    )
    .bind(professional)
    .bind(shift)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((period, open_shift, person)) = open {
        return Ok((open_shift == shift && person == professional).then_some(period));
    }
    // The entry carries the moment the evidence was complete, not the moment of review.
    sqlx::query_scalar(
        "INSERT INTO work_periods(shift_id,professional_id,recorded_by,entered_at)
         SELECT s.id,$2,(SELECT u.id FROM users u WHERE u.professional_id=$2 AND u.active LIMIT 1),
                date_trunc('second',greatest(r.photo_at,r.located_at))
         FROM shifts s JOIN presence_requests r ON r.id=$3
         WHERE s.id=$1 AND greatest(r.photo_at,r.located_at)<s.ends_at
           AND NOT EXISTS (SELECT 1 FROM coverage_queue q WHERE q.id=s.id)
           AND NOT EXISTS (SELECT 1 FROM work_periods w WHERE w.voided_at IS NULL
               AND (w.shift_id=$1 OR w.professional_id=$2)
               AND w.exited_at>greatest(r.photo_at,r.located_at))
         RETURNING id",
    )
    .bind(shift)
    .bind(professional)
    .bind(request)
    .fetch_optional(conn)
    .await
}

/// Decides once both pieces arrived, and says what to tell the professional.
async fn evaluate(pool: &PgPool, id: i32) -> Result<String, sqlx::Error> {
    let mut tx = pool.begin().await?;
    type Row = (i32, i32, i32, bool, Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<i32>);
    let row: Option<Row> = sqlx::query_as(
        "SELECT r.shift_id,r.version,r.professional_id,r.photo IS NOT NULL,r.latitude,r.longitude,
                l.latitude,l.longitude,l.radius_m
         FROM presence_requests r JOIN shifts s ON s.id=r.shift_id JOIN locations l ON l.id=s.location_id
         WHERE r.id=$1 AND r.outcome IS NULL FOR UPDATE OF r",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((shift, version, professional, photo, lat, lon, site_lat, site_lon, radius)) = row
    else {
        return Ok("Esse pedido de presença já foi encerrado.".to_owned());
    };
    let (Some(lat), Some(lon), true) = (lat, lon, photo) else {
        return Ok(if photo {
            "Foto recebida. Agora envie sua *localização em tempo real* (clipe ou + → Localização → Localização em tempo real).".to_owned()
        } else {
            "Localização em tempo real recebida. Agora envie a *foto*.".to_owned()
        });
    };
    let metres = match (site_lat, site_lon) {
        (Some(a), Some(b)) => Some(distance((a, b), (lat, lon)).ceil().min(f64::from(i32::MAX)) as i32),
        _ => None,
    };
    let inside = matches!((metres, radius), (Some(metres), Some(radius)) if metres <= radius);
    let period = if inside {
        enter(&mut tx, shift, version, professional, id).await?
    } else {
        None
    };
    let outcome = if period.is_some() { "confirmed" } else { "review" };
    let at: String = sqlx::query_scalar(
        "UPDATE presence_requests SET outcome=$2,distance_m=$3,radius_m=$4,period_id=$5,
            decided_at=CASE WHEN $2='confirmed' THEN clock_timestamp() END
         WHERE id=$1 RETURNING to_char(greatest(photo_at,located_at) AT TIME ZONE 'America/Sao_Paulo','HH24:MI')",
    )
    .bind(id)
    .bind(outcome)
    .bind(metres)
    .bind(radius)
    .bind(period)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(if period.is_some() {
        format!("Presença confirmada. Entrada registrada às {at}. Ao terminar o plantão, envie *SAÍDA*.")
    } else {
        "Foto e localização recebidas. A coordenação vai conferir e confirmar sua presença.".to_owned()
    })
}

#[derive(Deserialize)]
pub struct Day {
    day: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Line {
    shift_id: i32,
    version: i32,
    professional: String,
    phone: Option<String>,
    location: String,
    starts_at: String,
    ends_at: String,
    /// The shift can still receive a request.
    open: bool,
    has_radius: bool,
    request: Option<Value>,
}

/// The day's shifts with the latest request of each one.
pub async fn list(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Query(input): Query<Day>,
) -> Result<Json<Vec<Line>>, Error> {
    coordination(&user)?;
    let day = NaiveDate::parse_from_str(&input.day, "%Y-%m-%d").map_err(|_| (INVALID, "Data inválida."))?;
    sqlx::query_as(
        "WITH bounds AS (SELECT $1::date::timestamp AT TIME ZONE 'America/Sao_Paulo' AS a,
                                ($1::date+1)::timestamp AT TIME ZONE 'America/Sao_Paulo' AS b)
         SELECT s.id AS shift_id,s.version,p.name AS professional,p.phone,l.name AS location,
            to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM HH24:MI') AS starts_at,
            to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM HH24:MI') AS ends_at,
            s.ends_at>now() AND NOT EXISTS (SELECT 1 FROM coverage_queue q WHERE q.id=s.id) AS open,
            l.radius_m IS NOT NULL AS has_radius,
            (SELECT jsonb_build_object('id',r.id,'origin',r.origin,
                'state',CASE WHEN r.outcome IS NOT NULL THEN r.outcome
                    WHEN r.delivery='failed' THEN 'failed'
                    WHEN r.version<>s.version OR s.ends_at<=now() THEN 'expired'
                    ELSE 'waiting' END,
                'delivery',r.delivery,
                'requested_at',to_char(r.requested_at AT TIME ZONE 'America/Sao_Paulo','DD/MM HH24:MI'),
                'photo',r.photo IS NOT NULL,'latitude',r.latitude,'longitude',r.longitude,
                'evidence_at',to_char(greatest(r.photo_at,r.located_at) AT TIME ZONE 'America/Sao_Paulo','DD/MM HH24:MI'),
                'distance_m',r.distance_m,'radius_m',r.radius_m,'entered',r.period_id IS NOT NULL,
                'note',r.note,'decided_by',u.name)
             FROM presence_requests r LEFT JOIN users u ON u.id=r.decided_by
             WHERE r.shift_id=s.id ORDER BY r.id DESC LIMIT 1) AS request
         FROM shifts s CROSS JOIN bounds JOIN professionals p ON p.id=s.professional_id
         JOIN locations l ON l.id=s.location_id
         WHERE s.starts_at<bounds.b AND s.ends_at>bounds.a ORDER BY s.starts_at,s.id",
    )
    .bind(day)
    .fetch_all(&pool)
    .await
    .map(Json)
    .map_err(db)
}

pub async fn photo(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
) -> Result<([(header::HeaderName, &'static str); 2], Vec<u8>), Error> {
    coordination(&user)?;
    let photo: Vec<u8> = sqlx::query_scalar("SELECT photo FROM presence_requests WHERE id=$1 AND photo IS NOT NULL")
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(db)?
        .ok_or((StatusCode::NOT_FOUND, "Foto não encontrada."))?;
    Ok((
        [(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, no-store")],
        photo,
    ))
}

#[derive(Deserialize)]
pub struct Decision {
    confirm: bool,
    note: String,
}

/// Coordination settles what the radius could not: confirm the entry or refuse it.
pub async fn decide(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Decision>,
) -> Result<StatusCode, Error> {
    coordination(&user)?;
    settle(&pool, id, user.id, input.confirm, &input.note).await
}

async fn settle(pool: &PgPool, id: i32, user: i32, confirm: bool, note: &str) -> Result<StatusCode, Error> {
    let note = note.trim();
    if !(1..=500).contains(&note.chars().count()) {
        return Err((INVALID, "Informe a justificativa em até 500 caracteres."));
    }
    let mut tx = pool.begin().await.map_err(db)?;
    let (shift, version, professional, evidence): (i32, i32, i32, bool) = sqlx::query_as(
        "SELECT shift_id,version,professional_id,photo IS NOT NULL OR located_at IS NOT NULL
         FROM presence_requests WHERE id=$1 AND (outcome IS NULL OR outcome='review') FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(STALE)?;
    let period = if confirm {
        if !evidence {
            return Err((INVALID, "Ainda não chegou foto nem localização para este pedido."));
        }
        let period = enter(&mut tx, shift, version, professional, id).await.map_err(db)?;
        Some(period.ok_or((
            StatusCode::CONFLICT,
            "Não foi possível registrar a entrada: o plantão mudou ou já há outra jornada no horário. Use Lançar período.",
        ))?)
    } else {
        None
    };
    sqlx::query(
        "UPDATE presence_requests SET outcome=$2,period_id=$3,decided_by=$4,note=$5,
            decided_at=clock_timestamp() WHERE id=$1",
    )
    .bind(id)
    .bind(if confirm { "confirmed" } else { "rejected" })
    .bind(period)
    .bind(user)
    .bind(note)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct Settings {
    /// The provider in use can carry the flow.
    available: bool,
    automatic: bool,
    revision: i32,
}

pub async fn settings(State(pool): State<PgPool>) -> Result<Json<Settings>, Error> {
    let (revision, automatic): (i32, bool) = sqlx::query_as(
        "SELECT revision,auto_enabled_at IS NOT NULL FROM presence_settings WHERE singleton",
    )
    .fetch_one(&pool)
    .await
    .map_err(db)?;
    Ok(Json(Settings {
        available: gateway().is_ok(),
        automatic,
        revision,
    }))
}

#[derive(Deserialize)]
pub struct Change {
    revision: i32,
    enabled: bool,
    authorized: bool,
}

pub async fn configure(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Json(change): Json<Change>,
) -> Result<StatusCode, Error> {
    if change.enabled {
        gateway().map_err(|error| if error == PENDING { error } else { (INVALID, error.1) })?;
        if !change.authorized {
            return Err((
                INVALID,
                "Confirme que os profissionais autorizaram o contato pelo WhatsApp.",
            ));
        }
    }
    sqlx::query(
        "UPDATE presence_settings SET revision=revision+1,changed_by=$1,changed_at=clock_timestamp(),
            auto_enabled_at=CASE WHEN $2 THEN clock_timestamp() END
         WHERE singleton AND revision=$3 AND (auto_enabled_at IS NOT NULL)<>$2 RETURNING revision",
    )
    .bind(user.id)
    .bind(change.enabled)
    .bind(change.revision)
    .fetch_optional(&pool)
    .await
    .map_err(db)?
    .ok_or(STALE)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
