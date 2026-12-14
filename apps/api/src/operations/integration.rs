//! All provider calls originate on the server. Neither IDs nor callback data can set the host.
pub mod bank;
pub mod invoice;

use super::{Error, INVALID, billing::date, db, text};
use crate::auth::CurrentUser;
use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::{PgConnection, PgPool};
use std::time::Duration;

const OFF: Error = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Integração indisponível neste ambiente. Confira a configuração do Asaas.",
);
const RETRY: Error = (
    StatusCode::BAD_GATEWAY,
    "Consulta ao Asaas indisponível. Tente atualizar mais tarde.",
);
const CHANGED: Error = (
    StatusCode::CONFLICT,
    "O registro mudou ou esta operação não está disponível. Atualize a cobrança.",
);
const MISMATCH: Error = (
    StatusCode::CONFLICT,
    "Os dados do Asaas não conferem com esta cobrança. Verifique o vínculo, a referência e o valor.",
);
const MISSING: Error = (StatusCode::NOT_FOUND, "Cobrança não encontrada.");

struct Provider {
    http: reqwest::Client,
    base: String,
    key: String,
    sandbox: bool,
    token: String,
    taxes: Option<Value>,
}

pub(crate) async fn probe() -> Result<&'static str, Error> {
    let provider = Provider::configured()?;
    let response = provider.request(reqwest::Method::GET, "myAccount/status/").send().await.map_err(|_| RETRY)?;
    if !response.status().is_success() {
        return Err((StatusCode::BAD_GATEWAY, "O Asaas recusou a consulta. Confira chave, ambiente e permissões da conta."));
    }
    Ok("O Asaas autorizou a consulta de situação da conta.")
}

pub(crate) fn parse_taxes(raw: &str) -> Option<Value> {
    let mut v: Value = serde_json::from_str(raw).ok()?;
    v["retainIss"].as_bool()?;
    for field in ["iss", "cofins", "csll", "inss", "ir", "pis"] {
        if !(0.0..=100.0).contains(&v[field].as_f64()?) {
            return None;
        }
        // JSON from the browser serializes whole percentages as integers.
        if v[field].as_f64()?.fract() == 0.0 {
            v[field] = json!(v[field].as_f64()? as i32)
        }
    }
    Some(v)
}

impl Provider {
    fn configured() -> Result<Self, Error> {
        let setting = |name| crate::integrations::setting(name).map_err(|_| OFF);
        let key = setting("ASAAS_API_KEY")?;
        let token = setting("ASAAS_WEBHOOK_TOKEN")?;
        let (sandbox, base) = match setting("ASAAS_ENVIRONMENT")?.as_str() {
            "sandbox" if key.starts_with("$aact_hmlg_") => {
                (true, "https://api-sandbox.asaas.com/v3")
            }
            "production" if crate::integrations::managed() && key.starts_with("$aact_prod_") => {
                (false, "https://api.asaas.com/v3")
            }
            _ => return Err(OFF),
        };
        if !(32..=255).contains(&token.len())
            || !token.bytes().all(|b| b.is_ascii_graphic())
            || key == token
        {
            return Err(OFF);
        }
        let http = reqwest::Client::builder()
            .user_agent("HOMECARE/1.0")
            .timeout(Duration::from_secs(6))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| OFF)?;
        let taxes = setting("ASAAS_NFSE_TAXES")
            .ok()
            .and_then(|s| parse_taxes(&s));
        Ok(Self {
            http,
            base: base.into(),
            key,
            token,
            sandbox,
            taxes,
        })
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, format!("{}/{}", self.base, path))
            .header("access_token", &self.key)
    }

    async fn get(&self, kind: Kind, id: &str) -> Result<Value, Error> {
        if !identifier(id, kind.prefix()) {
            return Err(INVALID_ID);
        }
        let path = format!("{}/{id}", kind.path());
        let res = self
            .request(reqwest::Method::GET, &path)
            .send()
            .await
            .map_err(|_| RETRY)?;
        if res.status() == StatusCode::NOT_FOUND {
            return Err(MISMATCH);
        }
        if !res.status().is_success() {
            return Err(RETRY);
        }
        let data: Value = res.json().await.map_err(|_| RETRY)?;
        if data["id"] != id {
            return Err(MISMATCH);
        }
        Ok(data)
    }
}

const INVALID_ID: Error = (INVALID, "Identificador do Asaas inválido.");
fn identifier(id: &str, prefix: &str) -> bool {
    id.len() <= 100
        && id.strip_prefix(prefix).is_some_and(|tail| {
            !tail.is_empty()
                && tail
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
}

// Reject fractional cents; never round a provider amount to make it match.
fn cents(v: &Value) -> Option<i64> {
    let raw = v.as_number()?.to_string();
    let (whole, decimals) = raw.split_once('.').unwrap_or((&raw, ""));
    if !whole.bytes().all(|b| b.is_ascii_digit()) || decimals.len() > 2 {
        return None;
    }
    format!("{whole}{decimals:0<2}").parse().ok()
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bank,
    Invoice,
}
impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Bank => "pay_",
            Self::Invoice => "inv_",
        }
    }
    fn path(self) -> &'static str {
        match self {
            Self::Bank => "payments",
            Self::Invoice => "invoices",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Bank => "bank",
            Self::Invoice => "invoice",
        }
    }
}

#[derive(sqlx::FromRow, Serialize)]
struct Event {
    kind: String,
    source: String,
    result: String,
    actor: Option<String>,
    at: String,
}

#[derive(Serialize)]
pub struct Details {
    enabled: bool,
    taxes: Option<Value>,
    document: Option<invoice::Document>,
    bank_customer: Option<String>,
    events: Vec<Event>,
}

pub async fn details(
    State(pool): State<PgPool>,
    Path(id): Path<i32>,
) -> Result<Json<Details>, Error> {
    let (sandbox, bank_customer): (bool, Option<String>) =
        sqlx::query_as("SELECT sandbox,bank_customer FROM charges WHERE id=$1")
            .bind(id)
            .fetch_optional(&pool)
            .await
            .map_err(db)?
            .ok_or(MISSING)?;
    let provider = Provider::configured().ok().filter(|p| p.sandbox == sandbox);
    let document = invoice::document(&pool, id).await?;
    let events=sqlx::query_as("SELECT e.kind,e.source,e.result,u.name AS actor,
        to_char(e.created_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS at
        FROM billing_events e LEFT JOIN users u ON u.id=e.actor WHERE e.charge_id=$1 ORDER BY e.id DESC LIMIT 15")
        .bind(id).fetch_all(&pool).await.map_err(db)?;
    Ok(Json(Details {
        enabled: provider.is_some(),
        taxes: provider.and_then(|p| p.taxes),
        document,
        bank_customer,
        events,
    }))
}

struct Audit<'a> {
    source: &'static str,
    actor: Option<i32>,
    event_id: Option<&'a str>,
}
impl Audit<'_> {
    async fn record(
        &self,
        tx: &mut PgConnection,
        id: i32,
        kind: Kind,
        result: &str,
    ) -> Result<bool, Error> {
        let inserted = sqlx::query(
            "INSERT INTO billing_events(charge_id,sandbox,kind,source,actor,result,event_id)
            SELECT id,sandbox,$2,$3,$4,$5,$6 FROM charges WHERE id=$1
            ON CONFLICT (sandbox,event_id) DO NOTHING",
        )
        .bind(id)
        .bind(kind.name())
        .bind(self.source)
        .bind(self.actor)
        .bind(result)
        .bind(self.event_id)
        .execute(tx)
        .await
        .map_err(db)?;
        Ok(inserted.rows_affected() == 1)
    }
}

#[derive(Deserialize)]
pub struct Refresh {
    kind: Kind,
    invoice_id: Option<String>,
}

pub async fn refresh(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<Refresh>,
) -> Result<StatusCode, Error> {
    let provider = Provider::configured()?;
    let (bank,invoice):(Option<String>,Option<String>)=sqlx::query_as(
        "SELECT c.bank_payment_id,n.external_id FROM charges c LEFT JOIN service_invoices n ON n.charge_id=c.id
         WHERE c.id=$1 AND c.sandbox=$2")
        .bind(id).bind(provider.sandbox).fetch_optional(&pool).await.map_err(db)?.ok_or(OFF)?;
    let external = match input.kind {
        Kind::Bank => bank,
        Kind::Invoice => invoice.or(input.invoice_id),
    }
    .ok_or(INVALID_ID)?;
    let audit = Audit {
        source: "refresh",
        actor: Some(user.id),
        event_id: None,
    };
    reconcile(&pool, &provider, id, input.kind, &external, audit).await
}

async fn reconcile(
    pool: &PgPool,
    provider: &Provider,
    id: i32,
    kind: Kind,
    external: &str,
    audit: Audit<'_>,
) -> Result<StatusCode, Error> {
    let data = provider.get(kind, external).await?;
    match kind {
        Kind::Bank => bank::apply(pool, provider, id, &data, audit).await?,
        Kind::Invoice => invoice::apply(pool, provider, id, &data, audit).await?,
    };
    Ok(StatusCode::OK)
}

pub async fn webhook(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, Error> {
    process_webhook(&pool, &Provider::configured()?, &headers, &body).await
}

async fn process_webhook(
    pool: &PgPool,
    provider: &Provider,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<StatusCode, Error> {
    use hmac::{Hmac, Mac};
    let forbidden = (StatusCode::FORBIDDEN, "Notificação não autorizada.");
    let token = headers
        .get("asaas-access-token")
        .ok_or(forbidden)?
        .as_bytes();
    let mac = |key: &[u8]| {
        Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts arbitrary key length")
    };
    mac(provider.token.as_bytes())
        .verify_slice(&mac(token).finalize().into_bytes())
        .map_err(|_| forbidden)?;
    let bad = (StatusCode::BAD_REQUEST, "Evento inválido.");
    let payload: Value = serde_json::from_slice(body).map_err(|_| bad)?;
    let event = payload["event"].as_str().ok_or(bad)?;
    let (kind, object) = if event.starts_with("PAYMENT_") {
        (Kind::Bank, "payment")
    } else if event.starts_with("INVOICE_") {
        (Kind::Invoice, "invoice")
    } else {
        return Ok(StatusCode::OK);
    };
    let event_id = payload["id"]
        .as_str()
        .filter(|v| !v.is_empty() && v.len() <= 255)
        .ok_or(bad)?;
    let external = payload[object]["id"]
        .as_str()
        .filter(|v| identifier(v, kind.prefix()))
        .ok_or(bad)?;
    let sql = match kind {
        Kind::Bank => "SELECT id FROM charges WHERE sandbox=$1 AND bank_payment_id=$2",
        Kind::Invoice => {
            "SELECT charge_id FROM service_invoices WHERE sandbox=$1 AND external_id=$2"
        }
    };
    let mut id: Option<i32> = sqlx::query_scalar(sql)
        .bind(provider.sandbox)
        .bind(external)
        .fetch_optional(pool)
        .await
        .map_err(db)?;
    // The webhook can arrive while POST /invoices is still in flight. The
    // reference only locates a candidate. The GET must confirm it independently.
    if id.is_none()
        && matches!(kind, Kind::Invoice)
        && let Some(key) = payload[object]["externalReference"]
            .as_str()
            .and_then(|r| r.strip_prefix("hc-nf-"))
    {
        id=sqlx::query_scalar("SELECT n.charge_id FROM service_invoices n JOIN charges c ON c.id=n.charge_id
            WHERE n.sandbox=$1 AND c.request_id=$2 AND n.external_id IS NULL AND n.state IN ('sending','unknown')")
            .bind(provider.sandbox).bind(key).fetch_optional(pool).await.map_err(db)?;
    }
    let Some(id) = id else {
        return Ok(StatusCode::OK);
    };
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM billing_events WHERE sandbox=$1 AND event_id=$2)",
    )
    .bind(provider.sandbox)
    .bind(event_id)
    .fetch_one(pool)
    .await
    .map_err(db)?;
    if known {
        return Ok(StatusCode::OK);
    }
    // Webhooks only trigger a read. Never trust amounts or settlement from the payload.
    reconcile(
        pool,
        provider,
        id,
        kind,
        external,
        Audit {
            source: "webhook",
            actor: None,
            event_id: Some(event_id),
        },
    )
    .await
}

#[cfg(test)]
mod tests;
