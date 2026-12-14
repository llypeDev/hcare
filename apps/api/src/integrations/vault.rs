use super::{Error, Fields, INVALID, db};
use axum::{Json, extract::State, http::StatusCode};
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use std::{env, sync::RwLock};

pub type Key = [u8; 32];
const LOCKED: Error = (
    StatusCode::LOCKED,
    "Desbloqueie as credenciais com a chave de proteção original.",
);
const FAILED: Error = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Falha ao proteger as credenciais.",
);
static MEMORY: RwLock<Option<Key>> = RwLock::new(None);

fn decode(raw: &str) -> Result<Key, Error> {
    let mut key = [0u8; 32];
    hex::decode_to_slice(raw.trim(), &mut key)
        .map_err(|_| (INVALID, "A chave deve ter 64 caracteres hexadecimais."))?;
    Ok(key)
}
fn fingerprint(key: &Key) -> Vec<u8> {
    Sha256::digest(key).to_vec()
}

pub fn supplied() -> bool {
    env::var("INTEGRATIONS_KEY").is_ok_and(|s| !s.is_empty())
}
pub fn key() -> Result<Key, Error> {
    if supplied() {
        return decode(&env::var("INTEGRATIONS_KEY").unwrap_or_default());
    }
    MEMORY.read().map_err(|_| FAILED)?.ok_or(LOCKED)
}
pub async fn bind(conn: &mut PgConnection, key: &Key) -> Result<(), Error> {
    let hash = fingerprint(key);
    sqlx::query("INSERT INTO integration_vault(fingerprint) VALUES($1) ON CONFLICT DO NOTHING")
        .bind(&hash)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let current: Vec<u8> = sqlx::query_scalar("SELECT fingerprint FROM integration_vault")
        .fetch_one(conn)
        .await
        .map_err(db)?;
    if current != hash {
        return Err(LOCKED);
    }
    Ok(())
}
pub async fn state(pool: &PgPool) -> Result<&'static str, Error> {
    let hash: Option<Vec<u8>> = sqlx::query_scalar("SELECT fingerprint FROM integration_vault")
        .fetch_optional(pool)
        .await
        .map_err(db)?;
    Ok(match (hash, key()) {
        (Some(expected), Ok(k)) if expected == fingerprint(&k) => "ready",
        (Some(_), _) if supplied() => "invalid",
        (Some(_), _) => "locked",
        (None, Ok(_)) if supplied() => "ready",
        (None, _) if supplied() => "invalid",
        _ => "new",
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unlock {
    key: String,
    create: bool,
}
pub async fn unlock(
    State(pool): State<PgPool>,
    Json(input): Json<Unlock>,
) -> Result<StatusCode, Error> {
    if supplied() {
        return Err((INVALID, "O servidor gerencia a chave de proteção."));
    }
    let k = decode(&input.key)?;
    let initial = state(&pool).await? == "new";
    if initial != input.create {
        return Err((
            StatusCode::CONFLICT,
            "Atualize a Central e confira a chave.",
        ));
    }
    bind(&mut *pool.acquire().await.map_err(db)?, &k).await?;
    *MEMORY.write().map_err(|_| FAILED)? = Some(k);
    Ok(StatusCode::NO_CONTENT)
}
fn cipher(k: &Key) -> Result<LessSafeKey, Error> {
    Ok(LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, k).map_err(|_| FAILED)?,
    ))
}
pub fn seal(key: &Key, kind: &str, revision: i32, fields: &Fields) -> Result<Vec<u8>, Error> {
    let mut nonce = [0u8; 12];
    SystemRandom::new().fill(&mut nonce).map_err(|_| FAILED)?;
    let mut data = serde_json::to_vec(fields).map_err(|_| FAILED)?;
    cipher(key)?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(format!("homecare/v1/{kind}/{revision}").as_bytes()),
            &mut data,
        )
        .map_err(|_| FAILED)?;
    let mut output = nonce.to_vec();
    output.extend(data);
    Ok(output)
}
pub fn open(key: &Key, kind: &str, revision: i32, bytes: &[u8]) -> Result<Fields, Error> {
    let (nonce, data) = bytes.split_at_checked(12).ok_or(LOCKED)?;
    let mut data = data.to_vec();
    let plain = cipher(key)?
        .open_in_place(
            Nonce::try_assume_unique_for_key(nonce).map_err(|_| LOCKED)?,
            Aad::from(format!("homecare/v1/{kind}/{revision}").as_bytes()),
            &mut data,
        )
        .map_err(|_| LOCKED)?;
    serde_json::from_slice(plain).map_err(|_| LOCKED)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authenticated_by_service_and_revision() {
        let key = [31; 32];
        let m = Fields::from([("TOKEN".into(), "valor de teste".into())]);
        let mut c = seal(&key, "meta", 2, &m).unwrap();
        assert_ne!(c, seal(&key, "meta", 2, &m).unwrap());
        assert_eq!(open(&key, "meta", 2, &c).unwrap(), m);
        assert!(open(&key, "asaas", 2, &c).is_err());
        assert!(open(&key, "meta", 3, &c).is_err());
        c[13] ^= 1;
        assert!(open(&key, "meta", 2, &c).is_err());
    }
}
