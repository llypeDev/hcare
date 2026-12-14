use super::{Content, Error, Provider, Route, Submission, client, phone, setting, wppconnect};
use crate::auth::CurrentUser;
use axum::{Extension, Json, extract::State, http::StatusCode};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use sqlx::PgPool;
use std::time::Duration;

struct Channel {
    route: Route,
    provider: Provider,
    recipient: String,
    /// Only the official provider sends through an approved model.
    template: Option<String>,
    key: String,
}

impl Channel {
    fn configured() -> Option<Self> {
        let raw = setting("WHATSAPP_ALERT_PHONE").ok()?;
        let recipient = phone(&raw)?;
        let provider = Provider::configured().ok()?;
        let (route, template, secret, target) = match provider {
            Provider::Meta => {
                let template = setting("WHATSAPP_ALERT_TEMPLATE").ok()?;
                let account = setting("WHATSAPP_PHONE_NUMBER_ID").ok()?;
                let version = setting("WHATSAPP_GRAPH_VERSION").ok()?;
                let access = setting("WHATSAPP_ACCESS_TOKEN").ok()?;
                let secret = setting("WHATSAPP_APP_SECRET").ok()?;
                setting("WHATSAPP_VERIFY_TOKEN").ok()?;
                let url = format!("https://graph.facebook.com/{version}/{account}/messages");
                let target = format!("{account}:{recipient}:{template}");
                let route = Route::Meta { url, access, template: template.clone() };
                (route, Some(template), secret, target)
            }
            Provider::Wppconnect => {
                let gateway = wppconnect::Gateway::configured().ok()?;
                let secret = setting("WPPCONNECT_WEBHOOK_TOKEN").ok()?;
                let target = format!("wppconnect:{}:{recipient}", gateway.base);
                (Route::Wppconnect(gateway), None, secret, target)
            }
        };
        // Binding authorization to the provider, account, number and model prevents a
        // config change from silently forwarding a previous opt-in to a different target.
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).ok()?;
        mac.update(target.as_bytes());
        let key = hex::encode(mac.finalize().into_bytes());
        Some(Self { route, provider, recipient, template, key })
    }

    fn suffix(&self) -> &str {
        &self.recipient[self.recipient.len() - 4..]
    }
}

#[derive(Serialize, sqlx::FromRow)]
struct History {
    shift_id: i32,
    kind: String,
    suffix: String,
    attempt: i32,
    state: String,
    reserved_at: String,
}

#[derive(Serialize)]
pub struct Status {
    provider: Option<&'static str>,
    enabled: bool,
    revision: i32,
    key: Option<String>,
    suffix: Option<String>,
    template: Option<String>,
    history: Vec<History>,
}

fn db(error: sqlx::Error) -> Error {
    eprintln!("Falha ao consultar os avisos de ponto: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível consultar os avisos do WhatsApp.",
    )
}

pub async fn status(State(pool): State<PgPool>) -> Result<Json<Status>, Error> {
    let config = Channel::configured();
    let (revision, current): (i32, Option<String>) =
        sqlx::query_as("SELECT revision,target_key FROM whatsapp_alert_channel WHERE singleton")
            .fetch_one(&pool)
            .await
            .map_err(db)?;
    let history = sqlx::query_as(
        "SELECT shift_id,kind,suffix,attempt,state,
         to_char(reserved_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS reserved_at
         FROM whatsapp_alert_status ORDER BY id DESC LIMIT 20",
    )
    .fetch_all(&pool)
    .await
    .map_err(db)?;
    let key = config.as_ref().map(|c| c.key.clone());
    Ok(Json(Status {
        provider: config.as_ref().map(|c| c.provider.name()),
        enabled: key.is_some() && current == key,
        revision,
        key,
        suffix: config.as_ref().map(|c| c.suffix().to_owned()),
        template: config.and_then(|c| c.template),
        history,
    }))
}

#[derive(Deserialize)]
pub struct Change {
    revision: i32,
    key: Option<String>,
    enabled: bool,
    authorized: bool,
}

pub async fn configure(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Json(change): Json<Change>,
) -> Result<StatusCode, Error> {
    change_channel(&pool, Channel::configured().as_ref(), user.id, change).await
}

async fn change_channel(
    pool: &PgPool,
    channel: Option<&Channel>,
    user: i32,
    change: Change,
) -> Result<StatusCode, Error> {
    let stale = (
        StatusCode::PRECONDITION_FAILED,
        "A configuração mudou. Atualize e confira o destino.",
    );
    let target = if change.enabled {
        let channel = channel.ok_or((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Configure o WhatsApp de alertas no servidor.",
        ))?;
        if change.key.as_ref() != Some(&channel.key) {
            return Err(stale);
        }
        if !change.authorized {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "Confirme a autorização da coordenação.",
            ));
        }
        Some(&channel.key)
    } else {
        None
    };
    sqlx::query(
        "UPDATE whatsapp_alert_channel SET revision=revision+1,changed_by=$1,changed_at=clock_timestamp(),
         target_key=$2,enabled_at=CASE WHEN $2::text IS NOT NULL THEN clock_timestamp() END
         WHERE singleton AND revision=$3 AND target_key IS DISTINCT FROM $2 RETURNING revision"
    ).bind(user).bind(target).bind(change.revision).fetch_optional(pool).await.map_err(db)?.ok_or(stale)?;
    Ok(StatusCode::NO_CONTENT)
}

// Start only from the HTTP server, never from migration or user management commands.
pub fn start(pool: PgPool) {
    let Some(channel) = Channel::configured() else {
        return;
    };
    let Ok(client) = client() else {
        eprintln!("WhatsApp de alertas indisponível.");
        return;
    };
    tokio::spawn(async move {
        loop {
            for _ in 0..20 {
                match deliver_one(&pool, &client, &channel).await {
                    Ok(true) => (),
                    Ok(false) => break,
                    Err(error) => {
                        eprintln!("Falha ao processar avisos de ponto: {error}");
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
    });
}

#[derive(sqlx::FromRow)]
struct Attempt {
    token: String,
    shift_id: i32,
    kind: String,
    start: String,
}

async fn reserve(pool: &PgPool, channel: &Channel) -> Result<Option<Attempt>, sqlx::Error> {
    // The database determines the current stage and the retry window. Concurrent
    // instances may pick the same candidate, but only one receives a token.
    sqlx::query_as(
        "INSERT INTO whatsapp_alert_attempts(shift_id,version,kind,entry_id,channel_revision,suffix,attempt)
         SELECT e.shift_id,e.version,e.kind,e.entry_id,c.revision,$2,coalesce(prev.attempt,0)+1
         FROM whatsapp_alert_channel c CROSS JOIN whatsapp_alert_events e
         LEFT JOIN LATERAL (
             SELECT n.attempt,n.state,n.retry_at FROM whatsapp_alert_attempts n
             WHERE (n.shift_id,n.version,n.kind,n.entry_id)=(e.shift_id,e.version,e.kind,e.entry_id)
             ORDER BY n.attempt DESC LIMIT 1
         ) prev ON true
         WHERE c.singleton AND c.target_key=$1 AND e.occurred_at>=c.enabled_at
           AND e.occurred_at>=now()-interval '1 hour'
           AND (prev.attempt IS NULL OR (prev.state='failed' AND prev.attempt<3 AND prev.retry_at<=now()))
         ORDER BY e.occurred_at,e.shift_id LIMIT 1
         ON CONFLICT DO NOTHING
         RETURNING token,shift_id,kind,
             (SELECT to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI')
              FROM shifts s WHERE s.id=whatsapp_alert_attempts.shift_id) AS start"
    ).bind(&channel.key).bind(channel.suffix()).fetch_optional(pool).await
}

fn content(attempt: &Attempt) -> Content<'_> {
    let label = match attempt.kind.as_str() {
        "waiting" => "Entrada pendente",
        "possible" => "Possível falta, aguardando conferência",
        "late" => "Entrada em atraso",
        "missing" => "Plantão encerrado sem entrada, verificar com a equipe",
        "confirmed" => "Falta confirmada pela coordenação",
        _ => unreachable!("tipo de alerta validado pelo banco"),
    };
    Content::Alert { shift: attempt.shift_id, start: &attempt.start, label }
}

async fn deliver_one(
    pool: &PgPool,
    client: &reqwest::Client,
    channel: &Channel,
) -> Result<bool, sqlx::Error> {
    let Some(attempt) = reserve(pool, channel).await? else {
        return Ok(false);
    };
    deliver(pool, client, channel, attempt).await?;
    Ok(true)
}

async fn deliver(
    pool: &PgPool,
    client: &reqwest::Client,
    channel: &Channel,
    attempt: Attempt,
) -> Result<(), sqlx::Error> {
    // Do not hold a database transaction across a network request. Re-check
    // the reservation against fresh attendance, reviews and current consent.
    let current: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM whatsapp_alert_attempts n
         JOIN whatsapp_alert_channel c ON c.revision=n.channel_revision AND c.target_key=$2
         JOIN whatsapp_alert_events e USING (shift_id,version,kind,entry_id)
         WHERE n.token=$1 AND n.state='pending' AND e.occurred_at>=c.enabled_at
           AND e.occurred_at>=now()-interval '1 hour')",
    )
    .bind(&attempt.token)
    .bind(&channel.key)
    .fetch_one(pool)
    .await?;
    let (state, message, retry) = if current {
        match channel
            .route
            .submit(client, &channel.recipient, &attempt.token, &content(&attempt))
            .await
        {
            Submission::Accepted { message, .. } => ("sent", Some(message), false),
            Submission::NotConnected | Submission::Limited => ("failed", None, true),
            Submission::Refused => ("failed", None, false),
            Submission::Unknown => ("unknown", None, false),
        }
    } else {
        ("cancelled", None, false)
    };
    sqlx::query(
        "UPDATE whatsapp_alert_attempts SET state=$2,message_id=$3,
         retry_at=CASE WHEN $4 AND attempt<3 THEN clock_timestamp()+
             CASE WHEN attempt=1 THEN interval '1 minute' ELSE interval '5 minutes' END END
         WHERE token=$1 AND state='pending'",
    )
    .bind(attempt.token)
    .bind(state)
    .bind(message)
    .bind(retry)
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn update_delivery(
    pool: &PgPool,
    message: &str,
    token: Option<&str>,
    state: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE whatsapp_alert_attempts SET message_id=$1,state=$3,retry_at=NULL
         WHERE (message_id=$1 OR (message_id IS NULL AND token=$2))
           AND state IN ('pending','unknown','sent')",
    )
    .bind(message)
    .bind(token)
    .bind(state)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
