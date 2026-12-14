//! Official provider: the WhatsApp Business Cloud API, with approved templates,
//! quick-reply buttons and webhooks signed by Meta.
use super::{Content, Error, Submission, db, record_delivery, setting};
use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::PgPool;
use std::collections::HashMap;

pub mod check;

pub(super) struct Api {
    url: String,
    access: String,
    pub(super) account: String,
    pub(super) secret: String,
    pub(super) template: String,
}

impl Api {
    /// `template` names the setting that holds the approved model for this kind of message.
    pub(super) fn configured(template: &str) -> Result<Self, Error> {
        let access = setting("WHATSAPP_ACCESS_TOKEN")?;
        let account = setting("WHATSAPP_PHONE_NUMBER_ID")?;
        let version = setting("WHATSAPP_GRAPH_VERSION")?;
        let template = setting(template)?;
        let secret = setting("WHATSAPP_APP_SECRET")?;
        setting("WHATSAPP_VERIFY_TOKEN")?;
        Ok(Self {
            url: format!("https://graph.facebook.com/{version}/{account}/messages"),
            access,
            account,
            secret,
            template,
        })
    }

    #[cfg(test)]
    pub(super) fn test(url: &str, template: &str) -> Self {
        Self {
            url: url.into(),
            access: "dummy".into(),
            account: "business-test".into(),
            secret: "test-secret".into(),
            template: template.into(),
        }
    }

    pub(super) async fn send(
        &self,
        client: &reqwest::Client,
        recipient: &str,
        token: &str,
        content: &Content<'_>,
    ) -> Submission {
        let body = template_body(&self.template, recipient, token, content);
        submit(client, &self.url, &self.access, &body).await
    }
}

async fn submit(client:&reqwest::Client, url:&str, access:&str, body:&Value) -> Submission {
    let response = match client.post(url).bearer_auth(access).json(body).send().await {
        Ok(response) => response,
        Err(error) if error.is_connect() => return Submission::NotConnected,
        Err(_) => return Submission::Unknown,
    };
    match response.status() {
        StatusCode::TOO_MANY_REQUESTS => return Submission::Limited,
        StatusCode::REQUEST_TIMEOUT => return Submission::Unknown,
        status if status.is_client_error() => return Submission::Refused,
        status if !status.is_success() => return Submission::Unknown,
        _=>()
    }
    let Ok(result) = response.json::<Value>().await else { return Submission::Unknown };
    let Some(message) = result.pointer("/messages/0/id").and_then(Value::as_str).filter(|v|!v.is_empty())
        else { return Submission::Unknown };
    Submission::Accepted {
        message: message.to_owned(),
        wa_id: result.pointer("/contacts/0/wa_id").and_then(Value::as_str).map(str::to_owned)
    }
}

fn template_body(template: &str, recipient: &str, token: &str, content: &Content<'_>) -> Value {
    let text = |value: &str| json!({"type":"text","text":value});
    let button = |index: &str, answer: &str| {
        json!({"type":"button","sub_type":"quick_reply","index":index,
        "parameters":[{"type":"payload","payload":format!("{token}:{answer}")}]})
    };
    let components = match content {
        Content::Confirmation { start, end } => json!([
            {"type":"body","parameters":[text(start),text(end)]},
            button("0","confirm"),button("1","decline")]),
        Content::Alert { shift, start, label } => json!([
            {"type":"body","parameters":[text(&shift.to_string()),text(start),text(label)]}]),
    };
    json!({"messaging_product":"whatsapp","to":recipient,"type":"template","biz_opaque_callback_data":token,
        "template":{"name":template,"language":{"code":"pt_BR"},"components":components}})
}

pub async fn verify(Query(q): Query<HashMap<String, String>>) -> Result<String, Error> {
    if super::Provider::configured()? != super::Provider::Meta { return Err(super::PENDING); }
    if q.get("hub.mode").map(String::as_str) == Some("subscribe")
        && q.get("hub.verify_token") == Some(&setting("WHATSAPP_VERIFY_TOKEN")?)
    {
        return q
            .get("hub.challenge")
            .cloned()
            .ok_or((StatusCode::BAD_REQUEST, "Challenge ausente."));
    }
    Err((StatusCode::FORBIDDEN, "Verificação inválida."))
}

fn items<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v[key].as_array().into_iter().flatten()
}

pub async fn receive(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, Error> {
    if super::Provider::configured()? != super::Provider::Meta { return Err(super::PENDING); }
    receive_signed(
        &pool,
        headers,
        body,
        &setting("WHATSAPP_APP_SECRET")?,
        &setting("WHATSAPP_PHONE_NUMBER_ID")?,
    )
    .await
}

pub(super) async fn receive_signed(
    pool: &PgPool,
    headers: HeaderMap,
    body: Bytes,
    secret: &str,
    account: &str,
) -> Result<StatusCode, Error> {
    let forbidden = (StatusCode::FORBIDDEN, "Assinatura inválida.");
    let signature = headers
        .get("x-hub-signature-256")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("sha256="))
        .and_then(|s| hex::decode(s).ok())
        .ok_or(forbidden)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|_| forbidden)?;
    mac.update(&body);
    mac.verify_slice(&signature).map_err(|_| forbidden)?;
    let payload: Value =
        serde_json::from_slice(&body).map_err(|_| (StatusCode::BAD_REQUEST, "JSON inválido."))?;
    for value in items(&payload, "entry")
        .flat_map(|e| items(e, "changes"))
        .map(|c| &c["value"])
    {
        if value
            .pointer("/metadata/phone_number_id")
            .and_then(Value::as_str)
            != Some(account)
        {
            continue;
        }
        for status in items(value, "statuses") {
            let state = match status["status"].as_str() {
                Some("sent") => "sent",
                Some("delivered" | "read") => "delivered",
                Some("failed") => "failed",
                _ => continue,
            };
            let Some(message) = status["id"].as_str() else {
                continue;
            };
            record_delivery(pool, message, status["biz_opaque_callback_data"].as_str(), state,
                status["recipient_id"].as_str()).await.map_err(db)?;
        }
        for reply in items(value, "messages") {
            let Some((token, answer)) = reply
                .pointer("/button/payload")
                .and_then(Value::as_str)
                .and_then(|s| s.split_once(':'))
            else {
                continue;
            };
            let state = match answer {
                "confirm" => "confirmed",
                "decline" => "declined",
                _ => continue,
            };
            sqlx::query("UPDATE shift_confirmations c SET state=$1 FROM shifts s
                WHERE c.token=$2 AND $3 IN (c.recipient,c.wa_id) AND c.shift_id=s.id AND c.version=s.version
                AND s.starts_at>clock_timestamp() AND c.state IN ('pending','sent','delivered')")
                .bind(state).bind(token).bind(reply["from"].as_str()).execute(pool).await.map_err(db)?;
        }
    }
    Ok(StatusCode::OK)
}
