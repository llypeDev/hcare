//! Unofficial provider: a wppconnect-server sidecar driving a paired WhatsApp Web session.
//! It has no templates, buttons or signed webhooks, so messages are plain text, answers
//! are typed replies and the webhook is authenticated by a secret in its path.
use super::{Error, PENDING, Provider, Submission, client, db, record_delivery, setting};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::env;
use tokio::sync::OnceCell;

pub(super) struct Gateway {
    /// `{WPPCONNECT_URL}/api/{session}`
    pub(super) base: String,
    pub(super) session: String,
    secret: String,
    /// Tests supply the bearer token instead of asking the sidecar for one.
    token: Option<String>,
}

/// The bearer token is a salted hash of session and secret, valid until either changes.
/// Both come from the environment, so one per process is enough.
static TOKEN: OnceCell<String> = OnceCell::const_new();

impl Gateway {
    pub(super) fn configured() -> Result<Self, Error> {
        let url = setting("WPPCONNECT_URL")?;
        let session = match env::var("WPPCONNECT_SESSION") {
            Ok(value) if !value.is_empty() => setting("WPPCONNECT_SESSION")?,
            _ => "homecare".to_owned(),
        };
        let secret = setting("WPPCONNECT_SECRET_KEY")?;
        setting("WPPCONNECT_WEBHOOK_TOKEN")?;
        Ok(Self {
            base: format!("{}/api/{session}", url.trim_end_matches('/')),
            session,
            secret,
            token: None,
        })
    }

    #[cfg(test)]
    pub(super) fn test(url: &str) -> Self {
        Self {
            base: format!("{url}/api/homecare"),
            session: "homecare".into(),
            secret: "test-secret".into(),
            token: Some("test-token".into()),
        }
    }

    /// A failure here always precedes the send, so it is never ambiguous.
    async fn bearer(&self, client: &reqwest::Client) -> Result<String, Submission> {
        if let Some(token) = &self.token {
            return Ok(token.clone());
        }
        TOKEN
            .get_or_try_init(|| async {
                let url = format!("{}/{}/generate-token", self.base, self.secret);
                let response = client
                    .post(url)
                    .send()
                    .await
                    // The URL carries the secret. Keep it out of any error that gets logged.
                    .map_err(|_| Submission::NotConnected)?;
                if response.status().is_client_error() {
                    return Err(Submission::Refused);
                }
                let body = response
                    .json::<Value>()
                    .await
                    .map_err(|_| Submission::NotConnected)?;
                body["token"]
                    .as_str()
                    .filter(|token| !token.is_empty())
                    .map(str::to_owned)
                    .ok_or(Submission::NotConnected)
            })
            .await
            .cloned()
    }

    pub(super) async fn send(
        &self,
        client: &reqwest::Client,
        recipient: &str,
        text: &str,
    ) -> Submission {
        let token = match self.bearer(client).await {
            Ok(token) => token,
            Err(outcome) => return outcome,
        };
        let body = json!({"phone":recipient,"isGroup":false,"message":text});
        let request = client
            .post(format!("{}/send-message", self.base))
            .bearer_auth(token)
            .json(&body);
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) if error.is_connect() => return Submission::NotConnected,
            Err(_) => return Submission::Unknown,
        };
        match response.status().as_u16() {
            200 | 201 => (),
            // The sidecar checks the session (404) and looks the number up (502) before
            // sending, so both mean nothing left. A 500 comes from the send itself.
            404 | 502 => return Submission::NotConnected,
            429 => return Submission::Limited,
            400..=499 => return Submission::Refused,
            _ => return Submission::Unknown,
        }
        let Ok(result) = response.json::<Value>().await else {
            return Submission::Unknown;
        };
        let sent = &result["response"][0];
        let Some(message) = stanza(&sent["id"]) else {
            return Submission::Unknown;
        };
        Submission::Accepted {
            message: message.to_owned(),
            wa_id: number(&sent["to"]),
        }
    }

    pub(super) async fn get(&self, client: &reqwest::Client, path: &str) -> Option<Value> {
        let token = self.bearer(client).await.ok()?;
        let response = client
            .get(format!("{}/{path}", self.base))
            .bearer_auth(token)
            .send()
            .await
            .ok()?;
        response.json().await.ok()
    }

    /// WhatsApp may address a chat by an opaque LID instead of the phone number.
    async fn phone_of_lid(&self, client: &reqwest::Client, lid: &str) -> Option<String> {
        let entry = self.get(client, &format!("contact/pn-lid/{lid}")).await?;
        number(&entry["phoneNumber"])
    }
}

/// The stanza ID alone, because the chat part of a serialized message ID
/// (`true_5511...@c.us_3EB0...`) may switch between phone number and LID across events.
fn stanza(id: &Value) -> Option<&str> {
    let raw = id["id"]
        .as_str()
        .or_else(|| id["_serialized"].as_str())
        .or_else(|| id.as_str())?;
    let mut parts = raw.splitn(4, '_');
    let id = match (parts.next(), parts.next(), parts.next()) {
        (Some("true" | "false"), Some(_), Some(id)) => id,
        _ => raw,
    };
    Some(id).filter(|id| !id.is_empty())
}

/// Digits of a `5511...@c.us` chat ID, given as a string or as a serialized object.
fn number(wid: &Value) -> Option<String> {
    let raw = wid.as_str().or_else(|| wid["_serialized"].as_str())?;
    let (user, server) = raw.split_once('@')?;
    let user = user.split(':').next()?;
    (server == "c.us" && !user.is_empty() && user.bytes().all(|c| c.is_ascii_digit()))
        .then(|| user.to_owned())
}

fn answer(body: &str) -> Option<&'static str> {
    let text = body.trim().trim_end_matches(['.', '!']).trim().to_lowercase();
    match text.as_str() {
        "1" | "sim" | "confirmo" | "confirmar" | "confirmado" => Some("confirmed"),
        "2" | "não" | "nao" | "recuso" | "recusar" => Some("declined"),
        _ => None,
    }
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

pub async fn receive(
    State(pool): State<PgPool>,
    Path(token): Path<String>,
    Json(event): Json<Value>,
) -> Result<StatusCode, Error> {
    if Provider::configured()? != Provider::Wppconnect {
        return Err(PENDING);
    }
    let gateway = Gateway::configured()?;
    if !same(token.as_bytes(), setting("WPPCONNECT_WEBHOOK_TOKEN")?.as_bytes()) {
        return Err((StatusCode::FORBIDDEN, "Token inválido."));
    }
    apply(&pool, &gateway, &event).await.map_err(db)?;
    Ok(StatusCode::OK)
}

async fn apply(pool: &PgPool, gateway: &Gateway, event: &Value) -> Result<(), sqlx::Error> {
    if event["session"].as_str() != Some(&gateway.session) {
        return Ok(());
    }
    match event["event"].as_str() {
        Some("onack") => {
            let state = match event["ack"].as_i64() {
                Some(1) => "sent",
                Some(2..=4) => "delivered",
                Some(i64::MIN..=-1) => "failed",
                _ => return Ok(()),
            };
            if let Some(message) = stanza(&event["id"]) {
                record_delivery(pool, message, None, state, None).await?;
            }
        }
        Some("onmessage") => reply(pool, gateway, event).await?,
        _ => (),
    }
    Ok(())
}

async fn reply(pool: &PgPool, gateway: &Gateway, event: &Value) -> Result<(), sqlx::Error> {
    if event["fromMe"] == true || event["isGroupMsg"] == true || event["type"] != "chat" {
        return Ok(());
    }
    let Some(state) = event["body"].as_str().and_then(answer) else {
        return Ok(());
    };
    const OPEN: &str = "c.shift_id=s.id AND c.version=s.version AND s.starts_at>clock_timestamp()
        AND c.state IN ('pending','sent','delivered')";
    // A reply written on top of the request names its shift. Only the recipient's own
    // chat holds that message, so the quote also identifies who is answering.
    let quoted = event["quotedStanzaID"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| stanza(&event["quotedMsgId"]));
    if let Some(quoted) = quoted {
        sqlx::query(&format!(
            "UPDATE shift_confirmations c SET state=$1 FROM shifts s WHERE c.message_id=$2 AND {OPEN}"
        ))
        .bind(state)
        .bind(quoted)
        .execute(pool)
        .await?;
        return Ok(());
    }
    let from = &event["from"];
    let sender = match from.as_str() {
        Some(lid) if lid.ends_with("@lid") => match client() {
            Ok(client) => gateway.phone_of_lid(&client, lid).await,
            Err(_) => None,
        },
        _ => number(from),
    };
    let Some(sender) = sender else {
        return Ok(());
    };
    // A bare answer is only unambiguous while that number has a single open request.
    sqlx::query(&format!(
        "UPDATE shift_confirmations c SET state=$1 FROM shifts s
         WHERE $2 IN (c.recipient,c.wa_id) AND {OPEN} AND 1=(
            SELECT count(*) FROM shift_confirmations c JOIN shifts s ON s.id=c.shift_id
            WHERE $2 IN (c.recipient,c.wa_id) AND {OPEN})"
    ))
    .bind(state)
    .bind(sender)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Serialize)]
pub struct Session {
    provider: &'static str,
    status: Option<String>,
    qrcode: Option<String>,
}

/// Pairing state for the panel. The official provider has no session to pair.
pub async fn session() -> Result<Json<Session>, Error> {
    let provider = Provider::configured()?;
    let mut session = Session {
        provider: provider.name(),
        status: None,
        qrcode: None,
    };
    if provider == Provider::Wppconnect {
        let gateway = Gateway::configured()?;
        let state = gateway.get(&client()?, "status-session").await;
        session = read_state(state.as_ref());
    }
    Ok(Json(session))
}

/// Opens the browser session. A new device then gets a QR code through `session`.
pub async fn connect() -> Result<Json<Session>, Error> {
    if Provider::configured()? != Provider::Wppconnect {
        return Err(PENDING);
    }
    let gateway = Gateway::configured()?;
    let client = client()?;
    let state = match gateway.bearer(&client).await {
        Ok(token) => {
            let request = client
                .post(format!("{}/start-session", gateway.base))
                .bearer_auth(token)
                .json(&json!({"waitQrCode":false}));
            match request.send().await {
                Ok(response) => response.json::<Value>().await.ok(),
                Err(_) => None,
            }
        }
        Err(_) => None,
    };
    let mut session = read_state(state.as_ref());
    // The sidecar answers with the state from before the start it has just begun.
    if session.status.as_deref() == Some("CLOSED") {
        session.status = Some("INITIALIZING".into());
    }
    Ok(Json(session))
}

fn read_state(state: Option<&Value>) -> Session {
    let status = match state {
        None => "OFFLINE",
        Some(state) => state["status"].as_str().unwrap_or("CLOSED"),
    };
    let qrcode = state
        .filter(|_| status == "QRCODE")
        .and_then(|state| state["qrcode"].as_str())
        .filter(|image| image.starts_with("data:image/png;base64,"))
        .map(str::to_owned);
    Session {
        provider: Provider::Wppconnect.name(),
        status: Some(status.to_owned()),
        qrcode,
    }
}

#[cfg(test)]
mod tests;
