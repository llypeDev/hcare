//! Each request and worker cycle reads a consistent snapshot. Once the panel takes
//! ownership, a missing key or field must never re-enable a server credential.
use crate::{auth::CurrentUser, operations::integration, payroll::esocial, whatsapp};
use axum::{
    Extension, Json,
    extract::{Path, Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use std::{collections::BTreeMap, env, future::Future};

mod fields;
mod vault;
pub use vault::unlock;

type Fields = BTreeMap<String, String>;
type Error = (StatusCode, &'static str);
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const BAD: Error = (INVALID, "Confira os campos da integração.");
const STALE: Error = (
    StatusCode::CONFLICT,
    "Esta configuração mudou. Atualize a Central antes de continuar.",
);
fn db(_: sqlx::Error) -> Error {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Não foi possível consultar ou salvar a integração.",
    )
}

#[derive(sqlx::FromRow)]
struct Row {
    kind: String,
    revision: i32,
    enabled: bool,
    sealed: Option<Vec<u8>>,
    preferences: Option<String>,
}
const SELECT: &str = "SELECT kind,revision,enabled,sealed,preferences::text AS preferences FROM integration_settings";
impl Row {
    fn managed(&self) -> bool {
        self.sealed.is_some() || self.preferences.is_some()
    }
    fn values(&self) -> Result<Fields, Error> {
        if let Some(data) = &self.sealed {
            return vault::open(&vault::key()?, &self.kind, self.revision, data);
        }
        if let Some(json) = &self.preferences {
            return serde_json::from_str(json).map_err(|_| BAD);
        }
        Ok(fields::defaults(&self.kind))
    }
    fn snapshot(&self) -> Result<Config, Error> {
        let fields = self.values()?;
        if self.managed()
            && fields
                .get("WHATSAPP_PROVIDER")
                .is_some_and(|p| p == "wppconnect")
            && !fields
                .get("WPPCONNECT_URL")
                .is_some_and(|url| fields::trusted_url(url))
        {
            return Err(BAD);
        }
        Ok(Config {
            fields,
            enabled: self.enabled,
            managed: self.managed(),
        })
    }
    fn public(&self) -> Value {
        let result = self.values();
        let locked = result.is_err();
        let mut fields = result.unwrap_or_default();
        let ready = !locked && fields::validate(&self.kind, &fields, self.managed()).is_ok();
        if !self.managed() {
            fields::suggest(&self.kind, &mut fields);
        }
        // Never display credentials that were embedded into a legacy URL.
        if fields
            .get("WPPCONNECT_URL")
            .is_some_and(|url| !fields::trusted_url(url))
        {
            fields.remove("WPPCONNECT_URL");
        }
        let mut secrets = Vec::new();
        fields.retain(|name, _| {
            if fields::SECRET.contains(&name.as_str()) {
                secrets.push(name.clone());
                false
            } else {
                true
            }
        });
        json!({"kind":self.kind,"revision":self.revision,"managed":self.managed(),"enabled":self.enabled,
        "ready":ready,"locked":locked,"fields":fields,"secrets":secrets})
    }
}

async fn row(conn: &mut PgConnection, kind: &str, lock: bool) -> Result<Row, Error> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    sqlx::query_as(&format!("{SELECT} WHERE kind=$1{suffix}"))
        .bind(kind)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or((StatusCode::NOT_FOUND, "Integração desconhecida."))
}

#[derive(Default)]
struct Config {
    fields: Fields,
    enabled: bool,
    managed: bool,
}
tokio::task_local! {static CURRENT:Config;}
pub fn setting(name: &str) -> Result<String, env::VarError> {
    CURRENT
        .try_with(|c| {
            if c.enabled {
                c.fields.get(name).cloned()
            } else {
                None
            }
        })
        .map(|value| value.ok_or(env::VarError::NotPresent))
        .unwrap_or_else(|_| env::var(name))
}
pub fn managed() -> bool {
    CURRENT.try_with(|c| c.managed).unwrap_or(false)
}
async fn scope<T>(pool: &PgPool, kind: &str, f: impl Future<Output = T>) -> T {
    let config = async {
        let mut conn = pool.acquire().await.map_err(db)?;
        row(&mut conn, kind, false).await?.snapshot()
    }
    .await
    .unwrap_or_default();
    CURRENT.scope(config, f).await
}
pub async fn whatsapp_scope<T>(pool: &PgPool, f: impl Future<Output = T>) -> T {
    scope(pool, "whatsapp", f).await
}
pub async fn apply(State(pool): State<PgPool>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let kind = if path.starts_with("/api/whatsapp/")
        || path == "/api/time/alerts/whatsapp"
        || path.starts_with("/webhooks/w")
        || (path.starts_with("/api/shifts/")
            && (path.ends_with("/presence") || path.ends_with("/confirmation")))
    {
        "whatsapp"
    } else if path.starts_with("/api/folha/") {
        "esocial"
    } else if path == "/webhooks/asaas" || path.starts_with("/api/billing/") {
        "asaas"
    } else {
        return next.run(request).await;
    };
    scope(&pool, kind, next.run(request)).await
}

pub async fn places(State(pool): State<PgPool>) -> Result<Json<Value>, Error> {
    let r = row(&mut *pool.acquire().await.map_err(db)?, "places", false).await?;
    let f = r.values()?;
    let on = |key: &str| r.enabled && f.get(key).is_some_and(|v| v == "true");
    Ok(Json(
        json!({"map":on("MAP_ENABLED"),"cep":on("CEP_ENABLED"),"search":on("SEARCH_ENABLED"),
        "zoom":f.get("MAP_ZOOM").and_then(|v|v.parse::<i32>().ok()).unwrap_or(13)}),
    ))
}
pub async fn list(
    State(pool): State<PgPool>,
    Extension(user): Extension<CurrentUser>,
) -> Result<Response, Error> {
    let rows = sqlx::query_as::<_, Row>(SELECT)
        .fetch_all(&pool)
        .await
        .map_err(db)?;
    let items: Vec<_> = rows.iter().map(Row::public).collect();
    let history: String=sqlx::query_scalar("SELECT COALESCE(json_agg(h),'[]')::text FROM
        (SELECT i.id,kind,revision,u.name AS actor,created_at AS at,operation,ok,detail FROM integration_history i
         JOIN users u ON u.id=i.actor ORDER BY i.id DESC LIMIT 100) h").fetch_one(&pool).await.map_err(db)?;
    let history: Value = serde_json::from_str(&history).map_err(|_| BAD)?;
    use crate::auth::Level;
    let can = |module| user.level(module) != Level::None;
    let activity: String = sqlx::query_scalar(include_str!("integrations/activity.sql"))
        .bind(can("escala"))
        .bind(can("ponto"))
        .bind(can("whatsapp"))
        .bind(can("faturamento"))
        .bind(can("folha"))
        .bind(user.level("folha") == Level::Write)
        .fetch_one(&pool)
        .await
        .map_err(db)?;
    let activity: Value = serde_json::from_str(&activity).map_err(|_| BAD)?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"vault":vault::state(&pool).await?,
        "managed_key":vault::supplied(),"items":items,"history":history,"activity":activity})),
    )
        .into_response())
}
async fn record(
    conn: &mut PgConnection,
    r: &Row,
    actor: i32,
    action: &str,
    ok: bool,
    detail: &str,
) -> Result<(), Error> {
    sqlx::query("INSERT INTO integration_history(kind,revision,actor,operation,ok,detail) VALUES($1,$2,$3,$4,$5,$6)")
        .bind(&r.kind).bind(r.revision).bind(actor).bind(action).bind(ok).bind(detail)
        .execute(conn).await.map_err(db)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    revision: i32,
    action: String,
    #[serde(default)]
    fields: Fields,
    #[serde(default)]
    production: bool,
    certificate: Option<String>,
    password: Option<String>,
}

pub async fn save(
    State(pool): State<PgPool>,
    Path(kind): Path<String>,
    Extension(user): Extension<CurrentUser>,
    Json(mut input): Json<Change>,
) -> Result<StatusCode, Error> {
    let cert = if let Some(data) = input.certificate.take() {
        if kind != "esocial" || data.len() > 700_000 || input.action != "save" {
            return Err(BAD);
        }
        tokio::task::spawn_blocking(move || {
            fields::certificate(&data, input.password.as_deref().unwrap_or_default())
        })
        .await
        .map_err(|_| BAD)?
        .map(Some)?
    } else {
        None
    };
    let mut tx = pool.begin().await.map_err(db)?;
    let mut r = row(&mut tx, &kind, true).await?;
    if r.revision != input.revision {
        return Err(STALE);
    }
    let action = input.action.as_str();
    let previous = r.values()?;
    let mut switch = false;
    r.revision += 1;
    let detail = match action {
        "reset" if r.managed() => {
            r.enabled = false;
            r.sealed = None;
            r.preferences = None;
            "Configuração do painel removida. Padrões do servidor pausados."
        }
        "pause" | "resume" | "save" => {
            let mut values = previous.clone();
            match action {
                "pause" if r.enabled => r.enabled = false,
                "resume" if !r.enabled => r.enabled = true,
                "save" => {
                    if !r.managed() {
                        fields::suggest(&kind, &mut values);
                    }
                    fields::patch(&kind, &mut values, input.fields)?;
                    if let Some(cert) = cert {
                        values.insert("ESOCIAL_CERT".into(), cert);
                    }
                }
                _ => return Err(BAD),
            }
            if action != "pause" {
                fields::validate(&kind, &values, action == "save" || r.managed())?;
                if fields::production(&values) && !input.production {
                    return Err((INVALID, "Confirme o uso do ambiente de produção."));
                }
            }
            if action == "save" || r.managed() {
                if kind == "places" {
                    r.preferences = Some(json!(values).to_string());
                } else {
                    let key = vault::key()?;
                    vault::bind(&mut tx, &key).await?;
                    r.sealed = Some(vault::seal(&key, &kind, r.revision, &values)?);
                }
            }
            let production = fields::production(&values);
            switch = [
                "WHATSAPP_PROVIDER",
                "WPPCONNECT_URL",
                "WPPCONNECT_SESSION",
                "WHATSAPP_PHONE_NUMBER_ID",
                "WHATSAPP_ALERT_PHONE",
                "WPPCONNECT_SECRET_KEY",
            ]
            .iter()
            .any(|&k| previous.get(k) != values.get(k));
            match action {
                "pause" => "Integração pausada.",
                "resume" if production => "Integração retomada em produção.",
                "resume" => "Integração retomada.",
                _ if production => "Configuração de produção salva.",
                _ => "Configuração salva.",
            }
        }
        _ => return Err(BAD),
    };
    if kind == "whatsapp" && (switch || matches!(action, "pause" | "reset")) {
        sqlx::query("UPDATE whatsapp_alert_channel SET target_key=NULL,enabled_at=NULL,revision=revision+1,changed_by=$1,changed_at=clock_timestamp() WHERE singleton").bind(user.id).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("UPDATE presence_settings SET auto_enabled_at=NULL,revision=revision+1,changed_by=$1,changed_at=clock_timestamp() WHERE singleton").bind(user.id).execute(&mut *tx).await.map_err(db)?;
    }
    sqlx::query("UPDATE integration_settings SET enabled=$2,revision=$3,sealed=$4,preferences=$5::jsonb WHERE kind=$1")
        .bind(&kind).bind(r.enabled).bind(r.revision).bind(&r.sealed).bind(&r.preferences).execute(&mut *tx).await.map_err(db)?;
    record(&mut tx, &r, user.id, action, true, detail).await?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Test {
    revision: i32,
}
pub async fn check(
    State(pool): State<PgPool>,
    Path(kind): Path<String>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<Test>,
) -> Result<Json<Value>, Error> {
    let r = row(&mut *pool.acquire().await.map_err(db)?, &kind, false).await?;
    if r.revision != input.revision {
        return Err(STALE);
    }
    if !r.enabled {
        return Err((INVALID, "Retome a integração antes de testar."));
    }
    let config = r.snapshot()?;
    fields::validate(&kind, &config.fields, r.managed())?;
    let result = CURRENT
        .scope(config, async {
            match kind.as_str() {
                "whatsapp" => whatsapp::probe().await,
                "asaas" => integration::probe().await,
                "esocial" => esocial::probe().await,
                _ => fields::probe_places().await,
            }
        })
        .await;
    let detail = match result {
        Ok(s) => s,
        Err((_, s)) => s,
    };
    record(
        &mut *pool.acquire().await.map_err(db)?,
        &r,
        user.id,
        "check",
        result.is_ok(),
        detail,
    )
    .await?;
    Ok(Json(json!({"ok":result.is_ok(),"detail":detail})))
}
