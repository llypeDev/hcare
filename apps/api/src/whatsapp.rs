//! WhatsApp messaging. This file holds what both providers share: settings, the choice
//! of provider, message content, the confirmation request and delivery records.
//! `meta` is the official Cloud API and `wppconnect` the unofficial paired session.
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use sqlx::PgPool;
use std::time::Duration;

pub mod check;
pub mod meta;
pub mod notifications;
pub mod presence;
pub mod wppconnect;

type Error = (StatusCode, &'static str);
pub(crate) fn valid_setting(name: &str, value: &str) -> bool {
    if value.is_empty() || value.trim() != value || value.chars().any(char::is_control) {
        return false;
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    match name {
        "WHATSAPP_GRAPH_VERSION" => value.strip_prefix('v')
            .and_then(|v| v.split_once('.'))
            .is_some_and(|(major, minor)| digits(major) && digits(minor)),
        "WHATSAPP_PHONE_NUMBER_ID" | "WHATSAPP_BUSINESS_ACCOUNT_ID" | "WHATSAPP_APP_ID" => digits(value),
        "WHATSAPP_ALERT_TEMPLATE" | "WHATSAPP_TEMPLATE" => value.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'),
        "WHATSAPP_ALERT_PHONE" => value.starts_with('+') && phone(value).is_some(),
        "WHATSAPP_ACCESS_TOKEN" => value.bytes().all(|c| c.is_ascii_graphic()),
        "WHATSAPP_PROVIDER" => matches!(value, "meta" | "wppconnect"),
        "WPPCONNECT_URL" => (value.starts_with("http://") || value.starts_with("https://"))
            && value.bytes().all(|c| c.is_ascii_graphic()),
        // These three travel in URL paths, so keep them to unreserved characters.
        "WPPCONNECT_SESSION" => path_safe(value),
        "WPPCONNECT_SECRET_KEY" => path_safe(value) && value != "THISISMYSECURETOKEN",
        "WPPCONNECT_WEBHOOK_TOKEN" => path_safe(value) && value.len() >= 24,
        _ => true,
    }
}

fn path_safe(value: &str) -> bool {
    value.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

const PENDING: Error = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Integração do WhatsApp pendente. Configure o provedor e o webhook na Central de Integrações.",
);

fn setting(name: &str) -> Result<String, Error> {
    crate::integrations::setting(name).ok().filter(|v| valid_setting(name, v)).ok_or(PENDING)
}

#[derive(Clone, Copy, PartialEq)]
enum Provider {
    Meta,
    Wppconnect,
}

impl Provider {
    /// The official Cloud API stays the default, so existing deployments keep working.
    fn configured() -> Result<Self, Error> {
        match crate::integrations::setting("WHATSAPP_PROVIDER") {
            Err(_) => Ok(Self::Meta),
            Ok(value) if value.is_empty() || value == "meta" => Ok(Self::Meta),
            Ok(value) if value == "wppconnect" => Ok(Self::Wppconnect),
            Ok(_) => Err(PENDING),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Meta => "meta",
            Self::Wppconnect => "wppconnect",
        }
    }
}

/// What a message says, independent of the provider that carries it.
enum Content<'a> {
    Confirmation { start: &'a str, end: &'a str },
    Alert { shift: i32, start: &'a str, label: &'a str },
}

impl Content<'_> {
    /// Free text for the unofficial provider. Without buttons, the answer is a typed reply.
    fn text(&self) -> String {
        match self {
            Self::Confirmation { start, end } => format!(
                "*Homecare — confirmação de plantão*\n\nSeu plantão está previsto de {start} até {end} (horário de São Paulo). Você pode assumir esse plantão?\n\nResponda *1* para confirmar ou *2* para recusar. Se houver mais de um pedido em aberto, responda em cima da mensagem do plantão desejado."
            ),
            Self::Alert { shift, start, label } => format!(
                "Alerta de ponto do plantão {shift}, com início previsto em {start} (São Paulo). {label}. Consulte Ponto → Alertas no Homecare."
            ),
        }
    }
}

/// Where a kind of message goes. Built per request, so each one sees the current settings.
enum Route {
    Meta(meta::Api),
    Wppconnect(wppconnect::Gateway),
}

impl Route {
    fn confirmation() -> Result<Self, Error> {
        Ok(match Provider::configured()? {
            Provider::Meta => Self::Meta(meta::Api::configured("WHATSAPP_TEMPLATE")?),
            Provider::Wppconnect => Self::Wppconnect(wppconnect::Gateway::configured()?),
        })
    }

    async fn submit(
        &self,
        client: &reqwest::Client,
        recipient: &str,
        token: &str,
        content: &Content<'_>,
    ) -> Submission {
        match self {
            Self::Meta(api) => api.send(client, recipient, token, content).await,
            Self::Wppconnect(gateway) => gateway.send(client, recipient, &content.text()).await,
        }
    }
}

#[derive(serde::Serialize)]
pub struct Overview {
    provider: &'static str,
    /// Every setting the provider needs is present and well formed.
    configured: bool,
    /// Pairing state. Only the unofficial provider has a session.
    status: Option<String>,
    qrcode: Option<String>,
}

/// What the panel's WhatsApp page shows, whichever provider is in use.
pub async fn overview() -> Result<Json<Overview>, Error> {
    let provider = Provider::configured()?;
    let mut overview = Overview {
        provider: provider.name(),
        configured: false,
        status: None,
        qrcode: None,
    };
    match provider {
        Provider::Meta => overview.configured = meta::Api::configured("WHATSAPP_TEMPLATE").is_ok(),
        Provider::Wppconnect => {
            if let Ok(gateway) = wppconnect::Gateway::configured() {
                let (status, qrcode) = gateway.session(&client()?).await;
                overview.configured = true;
                overview.status = Some(status);
                overview.qrcode = qrcode;
            }
        }
    }
    Ok(Json(overview))
}

fn db(error: sqlx::Error) -> Error {
    eprintln!("Falha no registro de confirmação: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível consultar ou registrar a confirmação.",
    )
}

fn phone(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let number = raw.strip_prefix('+').unwrap_or(raw);
    if !number
        .chars()
        .all(|c| c.is_ascii_digit() || " ()-.".contains(c))
    {
        return None;
    }
    let mut digits: String = number.chars().filter(char::is_ascii_digit).collect();
    // A trunk prefix such as "011" must be rejected before the country code hides it.
    if digits.starts_with('0') {
        return None;
    }
    if !raw.starts_with('+') && matches!(digits.len(), 10 | 11) {
        digits.insert_str(0, "55");
    }
    if !(10..=15).contains(&digits.len()) {
        return None;
    }
    Some(digits)
}

#[derive(Deserialize)]
pub struct SendRequest {
    version: i32,
    phone: String,
    authorized: bool,
}

pub async fn send(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
    Json(input): Json<SendRequest>,
) -> Result<StatusCode, Error> {
    if !input.authorized {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Confira a autorização do profissional para receber a mensagem.",
        ));
    }
    dispatch(&pool, id, input, &Route::confirmation()?).await
}

async fn dispatch(
    pool: &PgPool,
    id: i32,
    input: SendRequest,
    route: &Route,
) -> Result<StatusCode, Error> {
    let client = client()?;
    let mut tx = pool.begin().await.map_err(db)?;
    let (raw, start, end): (Option<String>,String,String) = sqlx::query_as(
        "SELECT p.phone, to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI'),
         to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI')
         FROM shifts s JOIN professionals p ON p.id=s.professional_id
         WHERE s.id=$1 AND s.version=$2 AND s.coverage_by IS NULL AND s.starts_at > clock_timestamp() FOR SHARE OF s,p")
        .bind(id).bind(input.version).fetch_optional(&mut *tx).await.map_err(db)?
        .ok_or((StatusCode::CONFLICT,"O plantão mudou ou já começou. Atualize a escala."))?;
    let recipient = raw.as_deref().and_then(phone).ok_or((
        StatusCode::UNPROCESSABLE_ENTITY,
        "Confira o telefone do profissional, incluindo o DDD.",
    ))?;
    if Some(&recipient) != phone(&input.phone).as_ref() {
        return Err((StatusCode::CONFLICT, "O telefone mudou. Reabra o plantão."));
    }
    // Reserve before network I/O. Only a definite rejection or delivery failure permits a retry.
    let token: String = sqlx::query_scalar(
        "INSERT INTO shift_confirmations (shift_id,version,recipient) VALUES ($1,$2,$3)
         ON CONFLICT (shift_id,version) DO UPDATE SET token=gen_random_uuid()::text,
         state='pending',requested_at=clock_timestamp(),recipient=excluded.recipient,wa_id=NULL,message_id=NULL
         WHERE shift_confirmations.state='failed' RETURNING token",
    )
    .bind(id)
    .bind(input.version)
    .bind(&recipient)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or((
        StatusCode::CONFLICT,
        "Já existe uma solicitação para esta versão do plantão. Reabra a escala para consultar.",
    ))?;
    tx.commit().await.map_err(db)?;
    let content = Content::Confirmation { start: &start, end: &end };
    let unknown = (
        StatusCode::BAD_GATEWAY,
        "O WhatsApp ainda não confirmou o envio. A solicitação permanece pendente.",
    );
    let (message,wa_id) = match route.submit(&client,&recipient,&token,&content).await {
        Submission::Accepted { message,wa_id } => (message,wa_id),
        Submission::NotConnected => {
            mark_failed(pool, &token).await?;
            return Err((
                StatusCode::BAD_GATEWAY,
                "Não foi possível conectar ao WhatsApp. Nenhuma mensagem foi enviada. Confira a conexão e tente novamente.",
            ));
        }
        Submission::Refused | Submission::Limited => {
            mark_failed(pool, &token).await?;
            return Err((
                StatusCode::BAD_GATEWAY,
                "O WhatsApp recusou o envio. Confira o número do profissional e a configuração da conta.",
            ));
        }
        Submission::Unknown => return Err(unknown),
    };
    sqlx::query(
        "UPDATE shift_confirmations SET message_id=$2,wa_id=COALESCE($3,wa_id),
        state=CASE WHEN state='pending' THEN 'sent' ELSE state END WHERE token=$1",
    )
    .bind(token)
    .bind(message)
    .bind(wa_id)
    .execute(pool)
    .await
    .map_err(db)?;
    Ok(StatusCode::ACCEPTED)
}

pub(crate) async fn probe() -> Result<&'static str,Error> {
    let client = client()?;
    let failed = (StatusCode::BAD_GATEWAY, "Sem resposta válida do WhatsApp. Confira a conexão e as credenciais.");
    match Provider::configured()? {
        Provider::Meta => {
            let api = meta::Api::configured("WHATSAPP_TEMPLATE")?;
            let version = setting("WHATSAPP_GRAPH_VERSION")?;
            let url = format!("https://graph.facebook.com/{version}/{}",api.account);
            let result = client.get(url).bearer_auth(setting("WHATSAPP_ACCESS_TOKEN")?)
                .send().await.map_err(|_|failed)?.error_for_status().map_err(|_|failed)?
                .json::<serde_json::Value>().await.map_err(|_|failed)?;
            if result["id"] != api.account { return Err(failed); }
            Ok("Número localizado na API da Meta. A entrega de mensagens não foi testada.")
        }
        Provider::Wppconnect => {
            let (status,_) = wppconnect::Gateway::configured()?.session(&client).await;
            match status.as_str() {
                "OFFLINE" => Err(failed),
                "CONNECTED" | "isLogged" | "inChat" => Ok("Servidor e sessão conectados."),
                _ => Ok("Servidor acessível. Verifique o pareamento na tela WhatsApp."),
            }
        }
    }
}

fn client() -> Result<reqwest::Client,Error> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build().map_err(|_| (StatusCode::SERVICE_UNAVAILABLE,"Falha ao preparar a conexão com o WhatsApp."))
}

enum Submission {
    Accepted { message:String, wa_id:Option<String> },
    NotConnected,
    Limited,
    Refused,
    Unknown,
}

async fn mark_failed(pool: &PgPool, token: &str) -> Result<(), Error> {
    sqlx::query("UPDATE shift_confirmations SET state='failed' WHERE token=$1 AND state='pending'")
        .bind(token)
        .execute(pool)
        .await
        .map_err(db)?;
    Ok(())
}

/// Delivery progress from either provider, for alerts and confirmations alike.
async fn record_delivery(
    pool: &PgPool,
    message: &str,
    token: Option<&str>,
    state: &str,
    wa_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    notifications::update_delivery(pool, message, token, state).await?;
    presence::update_delivery(pool, message, state).await?;
    sqlx::query(
        "UPDATE shift_confirmations SET message_id=$1,wa_id=COALESCE(wa_id,$4),state=$3
        WHERE (message_id=$1 OR (message_id IS NULL AND token=$2))
        AND (state IN ('pending','sent') OR (state='delivered' AND $3='delivered'))",
    )
    .bind(message)
    .bind(token)
    .bind(state)
    .bind(wa_id)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
