use crate::attempts::Visitor;
use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use axum::{
    Extension, Json,
    extract::{Path, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{collections::BTreeMap, env, io::BufRead, sync::OnceLock};

const COOKIE: &str = "homecare_session";
const SESSION_HOURS: i32 = 12;
/// Wrong passwords for one account within 15 minutes, from any address. Each address has
/// much lower limits in `attempts`, so only many of them together reach this one.
const MAX_FAILURES: i32 = 50;
const MIN_PASSWORD: usize = 10;
/// Only coordination edits administrative data.
const EDITOR: &str = "coordenacao";
pub const WORKER: &str = "profissional";
const ROLES: [&str; 2] = [EDITOR, "dp"];

type Error = (StatusCode, &'static str);

/// Areas of the panel. Each user has one level per module.
pub const MODULES: [&str; 11] = [
    "escala", "coberturas", "ponto", "folha", "faturamento", "estoque", "whatsapp",
    "profissionais", "locais", "usuarios", "integracoes",
];
/// These screens have no read-only mode: the level is none or write.
const NO_READ_MODE: [&str; 5] = ["faturamento", "estoque", "whatsapp", "usuarios", "integracoes"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    None,
    Read,
    Write,
}

pub type Access = BTreeMap<String, Level>;

/// Profile defaults: coordination edits everything, DP reads the operation and
/// workers only reach their own time records.
fn default_access(role: &str) -> Access {
    MODULES
        .iter()
        .map(|module| {
            let level = match role {
                EDITOR => Level::Write,
                "dp" if !NO_READ_MODE.contains(module) => Level::Read,
                _ => Level::None,
            };
            (module.to_string(), level)
        })
        .collect()
}

/// The stored JSON overrides the defaults of the profile, module by module.
fn effective_access(role: &str, stored: Option<&str>) -> Access {
    let mut access = default_access(role);
    let custom = stored.and_then(|text| serde_json::from_str::<Access>(text).ok());
    if let (Some(custom), true) = (custom, role != WORKER) {
        for (module, level) in custom {
            if let Some(slot) = access.get_mut(&module) {
                *slot = level;
            }
        }
    }
    access
}

#[derive(Clone, Serialize)]
pub struct CurrentUser {
    pub(crate) id: i32,
    name: String,
    pub(crate) role: String,
    access: Access,
}

impl CurrentUser {
    pub fn level(&self, module: &str) -> Level {
        self.access.get(module).copied().unwrap_or(Level::None)
    }

    /// Highest level among the modules.
    pub fn best(&self, modules: &[&str]) -> Level {
        modules.iter().map(|module| self.level(module)).max().unwrap_or(Level::None)
    }

    /// Nobody manages an account that reaches more than they do, nor grants a level
    /// above their own. Otherwise managing users would open every other module.
    fn manages(&self, access: &Access) -> Result<(), Error> {
        if access.iter().all(|(module, level)| *level <= self.level(module)) {
            Ok(())
        } else {
            Err(ABOVE_OWN)
        }
    }
}

fn db(error: sqlx::Error) -> Error {
    eprintln!("Falha na autenticação: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Não foi possível verificar o acesso. Tente novamente.",
    )
}

fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default()
        .hash_password(password.as_bytes(), &salt)?
        .to_string())
}

fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
}

/// Unknown logins are verified against this hash so they take as long as known ones.
fn dummy_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| hash_password("login desconhecido").unwrap_or_default())
}

fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value)
}

fn cookie(value: &str, max_age: i32) -> String {
    // Set COOKIE_SECURE=true wherever the panel is served over HTTPS.
    let secure = if env::var("COOKIE_SECURE").is_ok_and(|v| v == "true") {
        "; Secure"
    } else {
        ""
    };
    format!("{COOKIE}={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}{secure}")
}

#[derive(Deserialize)]
pub struct Credentials {
    login: String,
    password: String,
}

/// Unknown logins, wrong passwords and locked accounts get the same answers.
pub async fn login(
    State(pool): State<PgPool>,
    visitor: Visitor,
    Json(input): Json<Credentials>,
) -> Result<Response, Error> {
    let invalid = (StatusCode::UNAUTHORIZED, "Usuário ou senha inválidos.");
    let login = input.login.trim().to_lowercase();
    let row: Option<(i32, String, String, String, bool, Option<String>)> = sqlx::query_as(
        "SELECT id, name, role, password_hash,
            COALESCE(failed_logins >= $2 AND locked_until > now(), false), access::text
         FROM users WHERE login = $1 AND active",
    )
    .bind(&login)
    .bind(MAX_FAILURES)
    .fetch_optional(&pool)
    .await
    .map_err(db)?;
    let hash = row.as_ref().map(|user| user.3.clone());
    let account = format!("{login} {}", hash.as_deref().unwrap_or_default());
    visitor.attempt(&account)?;
    let password = input.password;
    let matches = tokio::task::spawn_blocking(move || {
        verify_password(&password, hash.as_deref().unwrap_or_else(|| dummy_hash()))
    })
    .await
    .unwrap_or(false);
    let Some((id, name, role, hash, locked, stored)) = row else {
        return Err(invalid);
    };
    if locked || !matches {
        // `locked_until` closes the window that the first failure opens. Failures only lock
        // the account if they reach the limit inside it.
        sqlx::query(
            "UPDATE users SET
                failed_logins = CASE WHEN locked_until > now() THEN failed_logins + 1 ELSE 1 END,
                locked_until = CASE WHEN locked_until > now() THEN locked_until
                    ELSE now() + interval '15 minutes' END
             WHERE id = $1",
        )
        .bind(id)
        .execute(&pool)
        .await
        .map_err(db)?;
        return Err(invalid);
    }
    visitor.succeed(&account);
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("UPDATE users SET failed_logins = 0, locked_until = NULL
                 WHERE id = $1 AND active AND role=$2 AND password_hash=$3 RETURNING id")
        .bind(id).bind(&role).bind(&hash)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?.ok_or(invalid)?;
    sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let token: String = sqlx::query_scalar(
        "SELECT replace(gen_random_uuid()::text || gen_random_uuid()::text, '-', '')",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at)
         VALUES ($1, $2, now() + make_interval(hours => $3))",
    )
    .bind(token_hash(&token))
    .bind(id)
    .bind(SESSION_HOURS)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok((
        [(header::SET_COOKIE, cookie(&token, SESSION_HOURS * 3600))],
        Json(CurrentUser { id, name, access: effective_access(&role, stored.as_deref()), role }),
    )
        .into_response())
}

pub async fn logout(State(pool): State<PgPool>, headers: HeaderMap) -> Result<Response, Error> {
    if let Some(token) = session_token(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(token_hash(token))
            .execute(&pool)
            .await
            .map_err(db)?;
    }
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, cookie("", 0))],
    )
        .into_response())
}

pub async fn me(Extension(user): Extension<CurrentUser>) -> Json<CurrentUser> {
    Json(user)
}

/// Guards the administrative API: a valid session is required. The access rules
/// are applied by `guard` and `catalog_guard`. Access is read on every request,
/// so a change applies at once.
pub async fn require_session(
    State(pool): State<PgPool>,
    mut request: Request,
    next: Next,
) -> Response {
    let expired = (
        StatusCode::UNAUTHORIZED,
        "Sessão encerrada. Entre novamente.",
    );
    let Some(token) = session_token(request.headers()) else {
        return expired.into_response();
    };
    let user = sqlx::query_as::<_, (i32, String, String, Option<String>)>(
        "SELECT u.id, u.name, u.role, u.access::text FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND s.expires_at > now() AND u.active",
    )
    .bind(token_hash(token))
    .fetch_optional(&pool)
    .await;
    match user {
        Err(error) => db(error).into_response(),
        Ok(None) => expired.into_response(),
        Ok(Some((id, name, role, stored))) => {
            let access = effective_access(&role, stored.as_deref());
            request.extensions_mut().insert(CurrentUser { id, name, role, access });
            next.run(request).await
        }
    }
}

const READ_ONLY: Error = (
    StatusCode::FORBIDDEN,
    "Seu perfil permite apenas consulta.",
);

const NO_ACCESS: Error = (StatusCode::FORBIDDEN, "Você não tem acesso a esta área.");

const ABOVE_OWN: Error = (
    StatusCode::FORBIDDEN,
    "Você só pode gerenciar usuários com acesso igual ou menor que o seu.",
);

fn reads(request: &Request) -> bool {
    request.method() == Method::GET || request.method() == Method::HEAD
}

fn allow(has: Level, need: Level) -> Result<(), Error> {
    match has {
        _ if has >= need => Ok(()),
        Level::None => Err(NO_ACCESS),
        _ => Err(READ_ONLY),
    }
}

/// Reading needs the read level in one of the modules. Any other method needs write.
pub async fn guard(
    modules: &'static [&'static str],
    user: CurrentUser,
    request: Request,
    next: Next,
) -> Response {
    let need = if reads(&request) { Level::Read } else { Level::Write };
    match allow(user.best(modules), need) {
        Ok(()) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

/// Catalogs: other screens read the names for their lists, but only the module
/// of each catalog changes it.
pub async fn catalog_guard(
    Extension(user): Extension<CurrentUser>,
    request: Request,
    next: Next,
) -> Response {
    let own = if request.uri().path().starts_with("/api/catalog/professionals") {
        "profissionais"
    } else {
        "locais"
    };
    let result = if reads(&request) {
        allow(user.best(&[own, "escala", "coberturas", "ponto", "usuarios"]), Level::Read)
    } else {
        allow(user.level(own), Level::Write)
    };
    match result {
        Ok(()) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

fn check_password(password: &str) -> Result<(), Error> {
    if password.chars().count() < MIN_PASSWORD {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "A senha precisa ter pelo menos 10 caracteres.",
        ));
    }
    Ok(())
}

async fn hashed(password: String) -> Result<String, Error> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or((
            StatusCode::SERVICE_UNAVAILABLE,
            "Não foi possível salvar a senha. Tente novamente.",
        ))
}

fn check_profile<'a>(name: &'a str, role: &str, professional: Option<i32>) -> Result<&'a str, Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Informe o nome."));
    }
    if role != WORKER && !ROLES.contains(&role) {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Selecione um perfil."));
    }
    if (role == WORKER) != professional.is_some() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Confira o profissional vinculado ao perfil."));
    }
    Ok(name)
}

fn account_error(error: sqlx::Error) -> Error {
    if let Some(e) = error.as_database_error() {
        if e.is_unique_violation() {
            return (StatusCode::CONFLICT, "Este profissional já tem um login ativo.");
        }
        if e.is_foreign_key_violation() {
            return (StatusCode::UNPROCESSABLE_ENTITY, "Profissional não encontrado.");
        }
    }
    db(error)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Account {
    #[serde(skip)]
    stored: Option<String>,
    /// Effective level per module.
    #[sqlx(skip)]
    access: Access,
    /// Differs from the defaults of the profile.
    #[sqlx(skip)]
    custom: bool,
    professional_id: Option<i32>,
    id: i32,
    login: String,
    name: String,
    role: String,
    active: bool,
    #[serde(skip)]
    failed_logins: i32,
    locked: bool,
}

const ACCOUNT: &str = "id, login, name, role, professional_id, active, access::text AS stored,
    failed_logins, COALESCE(locked_until > now(), false) AS locked";

impl Account {
    fn with_access(mut self) -> Self {
        self.access = effective_access(&self.role, self.stored.as_deref());
        self.custom = self.access != default_access(&self.role);
        self.locked &= self.failed_logins >= MAX_FAILURES;
        self
    }
}

pub async fn list_users(State(pool): State<PgPool>) -> Result<Json<Vec<Account>>, Error> {
    let accounts: Vec<Account> = sqlx::query_as(&format!(
        "SELECT {ACCOUNT} FROM users ORDER BY active DESC, lower(name), id"
    ))
    .fetch_all(&pool)
    .await
    .map_err(db)?;
    Ok(Json(accounts.into_iter().map(Account::with_access).collect()))
}

#[derive(Deserialize)]
pub struct NewAccount {
    professional_id: Option<i32>,
    login: String,
    name: String,
    role: String,
    password: String,
}

pub async fn create_user(
    State(pool): State<PgPool>,
    Extension(me): Extension<CurrentUser>,
    Json(input): Json<NewAccount>,
) -> Result<(StatusCode, Json<Account>), Error> {
    let login = input.login.trim().to_lowercase();
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c);
    if login.is_empty() || !login.chars().all(allowed) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "No login, use apenas letras sem acento, números, ponto, hífen ou sublinhado.",
        ));
    }
    let name = check_profile(&input.name, &input.role, input.professional_id)?;
    me.manages(&default_access(&input.role))?;
    check_password(&input.password)?;
    let hash = hashed(input.password).await?;
    let account: Account = sqlx::query_as(&format!(
        "INSERT INTO users (login, name, role, password_hash, professional_id) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (login) DO NOTHING RETURNING {ACCOUNT}"
    ))
    .bind(login)
    .bind(name)
    .bind(&input.role)
    .bind(hash)
    .bind(input.professional_id)
    .fetch_optional(&pool)
    .await
    .map_err(account_error)?
    .ok_or((
        StatusCode::CONFLICT,
        "Já existe um usuário com este login.",
    ))?;
    Ok((StatusCode::CREATED, Json(account.with_access())))
}

#[derive(Deserialize)]
pub struct AccountChanges {
    professional_id: Option<i32>,
    name: String,
    role: String,
    active: bool,
    password: Option<String>,
}

pub async fn update_user(
    State(pool): State<PgPool>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<AccountChanges>,
) -> Result<Json<Account>, Error> {
    let name = check_profile(&input.name, &input.role, input.professional_id)?;
    // Keeps at least one active coordination user: nobody can lock themselves out.
    if id == me.id && (input.role != me.role || !input.active) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Você não pode desativar o seu próprio usuário nem mudar o seu perfil.",
        ));
    }
    let password = input.password.filter(|password| !password.is_empty());
    // `change_password` asks for the current one and ends the other sessions.
    if id == me.id && password.is_some() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Para trocar a sua senha, use Alterar senha no menu da sua conta.",
        ));
    }
    let hash = match password {
        Some(password) => {
            check_password(&password)?;
            Some(hashed(password).await?)
        }
        None => None,
    };
    let mut tx = pool.begin().await.map_err(db)?;
    let previous: (String, Option<i32>, Option<String>) = sqlx::query_as(
        "SELECT role, professional_id, access::text FROM users WHERE id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or((StatusCode::NOT_FOUND, "Usuário não encontrado."))?;
    me.manages(&effective_access(&previous.0, previous.2.as_deref()))?;
    if previous.0 != input.role {
        me.manages(&default_access(&input.role))?;
    }
    let changed_access = previous.0 != input.role || previous.1 != input.professional_id;
    if previous.1.is_some() && previous.1 != input.professional_id && hash.is_none() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY,
            "Defina uma nova senha ao trocar o vínculo de um profissional."));
    }
    // A new password also clears the lock left by wrong attempts. A new profile
    // goes back to its default access.
    let account: Account = sqlx::query_as(&format!(
        "UPDATE users SET name = $2, role = $3, active = $4, professional_id=$6,
            access = CASE WHEN role = $3 THEN access END,
            password_hash = COALESCE($5::text, password_hash),
            failed_logins = CASE WHEN $5::text IS NULL THEN failed_logins ELSE 0 END,
            locked_until = CASE WHEN $5::text IS NULL THEN locked_until END
         WHERE id = $1 RETURNING {ACCOUNT}"
    ))
    .bind(id)
    .bind(name)
    .bind(&input.role)
    .bind(input.active)
    .bind(&hash)
    .bind(input.professional_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(account_error)?
    .ok_or((StatusCode::NOT_FOUND, "Usuário não encontrado."))?;
    if (changed_access || hash.is_some() || !input.active) && id != me.id {
        sqlx::query("DELETE FROM sessions WHERE user_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    tx.commit().await.map_err(db)?;
    Ok(Json(account.with_access()))
}

#[derive(Deserialize)]
pub struct AccessChange {
    /// `null` restores the defaults of the profile.
    access: Option<Access>,
}

/// Sets what another user reaches in the panel. Takes effect on the next request.
pub async fn set_access(
    State(pool): State<PgPool>,
    Extension(me): Extension<CurrentUser>,
    Path(id): Path<i32>,
    Json(input): Json<AccessChange>,
) -> Result<Json<Account>, Error> {
    // Keeps at least one user able to manage access.
    if id == me.id {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Você não pode mudar o seu próprio acesso."));
    }
    let custom = input.access.unwrap_or_default();
    let invalid = custom.iter().any(|(module, level)| {
        !MODULES.contains(&module.as_str())
            || (*level == Level::Read && NO_READ_MODE.contains(&module.as_str()))
    });
    if invalid {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Confira os níveis de acesso."));
    }
    let mut tx = pool.begin().await.map_err(db)?;
    let (role, current): (String, Option<String>) =
        sqlx::query_as("SELECT role, access::text FROM users WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or((StatusCode::NOT_FOUND, "Usuário não encontrado."))?;
    if role == WORKER {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Profissionais acessam apenas o próprio ponto."));
    }
    me.manages(&effective_access(&role, current.as_deref()))?;
    let mut access = default_access(&role);
    access.extend(custom);
    me.manages(&access)?;
    // Equal to the profile defaults: nothing custom is kept.
    let stored = (access != default_access(&role))
        .then(|| serde_json::to_string(&access).unwrap_or_default());
    let account: Account = sqlx::query_as(&format!(
        "UPDATE users SET access = $2::jsonb WHERE id = $1 RETURNING {ACCOUNT}"
    ))
    .bind(id)
    .bind(stored)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(Json(account.with_access()))
}

#[derive(Deserialize)]
pub struct PasswordChange {
    current: String,
    new: String,
}

/// Any signed-in user changes their own password. Other sessions of the user end.
pub async fn change_password(
    State(pool): State<PgPool>,
    Extension(me): Extension<CurrentUser>,
    visitor: Visitor,
    headers: HeaderMap,
    Json(input): Json<PasswordChange>,
) -> Result<StatusCode, Error> {
    check_password(&input.new)?;
    if input.new == input.current {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "A nova senha precisa ser diferente da atual.",
        ));
    }
    let stored: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(me.id)
        .fetch_one(&pool)
        .await
        .map_err(db)?;
    let account = format!("{} {stored}", me.id);
    visitor.attempt(&account)?;
    let current = input.current;
    let matches = tokio::task::spawn_blocking(move || verify_password(&current, &stored))
        .await
        .unwrap_or(false);
    if !matches {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Senha atual incorreta."));
    }
    visitor.succeed(&account);
    let hash = hashed(input.new).await?;
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(me.id)
        .bind(hash)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND token_hash <> $2")
        .bind(me.id)
        .bind(session_token(&headers).map(token_hash).unwrap_or_default())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `homecare-api set-user <login> <coordenacao|dp> <nome>`: creates the user or
/// resets password, profile, custom access and lock. The password is the first line of stdin.
pub async fn set_user(pool: &PgPool, args: &[String]) -> Result<(), String> {
    let usage = "Uso: homecare-api set-user <login> <coordenacao|dp> <nome completo>";
    let [login, role, name @ ..] = args else {
        return Err(usage.into());
    };
    let login = login.trim().to_lowercase();
    let name = name.join(" ");
    if login.is_empty() || name.trim().is_empty() || !ROLES.contains(&role.as_str()) {
        return Err(usage.into());
    }
    let mut password = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut password)
        .map_err(|error| error.to_string())?;
    // Windows PowerShell may put a byte order mark in front of piped text.
    let password = password
        .trim_start_matches('\u{feff}')
        .trim_end_matches(['\r', '\n']);
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!(
            "Informe na entrada padrão uma senha com pelo menos {MIN_PASSWORD} caracteres."
        ));
    }
    let hash = hash_password(password).map_err(|error| error.to_string())?;
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let id: i32 = sqlx::query_scalar(
        "INSERT INTO users (login, name, role, password_hash) VALUES ($1, $2, $3, $4)
         ON CONFLICT (login) DO UPDATE SET name = excluded.name, role = excluded.role,
            password_hash = excluded.password_hash, active = true, professional_id = NULL,
            access = NULL, failed_logins = 0, locked_until = NULL
         RETURNING id",
    )
    .bind(&login)
    .bind(name.trim())
    .bind(role)
    .bind(hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;
    println!("Usuário {login} salvo com o perfil {role}.");
    Ok(())
}

/// `homecare-api disable-user <login>`: blocks the login and ends its sessions.
pub async fn disable_user(pool: &PgPool, args: &[String]) -> Result<(), String> {
    let [login] = args else {
        return Err("Uso: homecare-api disable-user <login>".into());
    };
    let login = login.trim().to_lowercase();
    let id: Option<i32> =
        sqlx::query_scalar("UPDATE users SET active = false WHERE login = $1 RETURNING id")
            .bind(&login)
            .fetch_optional(pool)
            .await
            .map_err(|error| error.to_string())?;
    let id = id.ok_or_else(|| format!("Usuário {login} não encontrado."))?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    println!("Usuário {login} desativado.");
    Ok(())
}

#[cfg(test)]
pub async fn test_user(pool: &PgPool, login: &str, role: &str, password: &str) {
    sqlx::query("INSERT INTO users (login, name, role, password_hash) VALUES ($1, $1, $2, $3)")
        .bind(login)
        .bind(role)
        .bind(hash_password(password).unwrap())
        .execute(pool)
        .await
        .unwrap();
}
