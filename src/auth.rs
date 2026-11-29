use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use worker::*;

use crate::error::ApiError;

const SESSION_COOKIE: &str = "xui_cloud_session";
const SESSION_TTL_SECS: i64 = 86_400;

#[derive(Debug, Serialize, Deserialize)]
pub struct Session {
    pub user_id: i64,
    pub username: String,
    pub exp: i64,
}

/// Verify a password against the stored hash. Passwords are stored as
/// `sha256(username:password)` so D1 never holds a plaintext credential.
pub fn hash_password(username: &str, password: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!("{username}:{password}").as_bytes());
    hex(&hasher.finalize())
}

impl Session {
    pub fn issue(env: &Env, user_id: i64, username: &str) -> Result<Headers> {
        let session = Session {
            user_id,
            username: username.to_string(),
            exp: crate::now_secs() + SESSION_TTL_SECS,
        };
        let raw = serde_json::to_string(&session).map_err(Error::from)?;
        let token = seal(env, raw.as_bytes()).map_err(Error::from)?;

        let mut h = Headers::new();
        h.append(
            "Set-Cookie",
            &format!(
                "{SESSION_COOKIE}={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={SESSION_TTL_SECS}"
            ),
        )?;
        Ok(h)
    }

    pub fn clear_cookie() -> Result<Headers> {
        let mut h = Headers::new();
        h.append(
            "Set-Cookie",
            &format!("{SESSION_COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0"),
        )
        ?;
        Ok(h)
    }

    pub fn from_request(env: &Env, req: &Request) -> Option<Session> {
        let cookie = req.headers().get("Cookie").ok().flatten()?;
        let raw = cookie
            .split(';')
            .filter_map(|part| part.trim().split_once('='))
            .find(|(k, _)| *k == SESSION_COOKIE)
            .map(|(_, v)| v)?;
        let json = open(env, raw)?;
        let session: Session = serde_json::from_slice(&json).ok()?;
        if session.exp < crate::now_secs() {
            return None;
        }
        Some(session)
    }
}

/// Verify an `Authorization: Bearer <token>` header against `api_tokens`.
pub async fn require_api_token(db: &D1Database, req: &Request) -> Result<bool, ApiError> {
    let header = req
        .headers()
        .get("Authorization")
        .ok()
        .flatten()
        .unwrap_or_default();
    let token = header.trim_start_matches("Bearer ").trim();
    if token.is_empty() {
        return Ok(false);
    }
    let res = db
        .prepare("SELECT id FROM api_tokens WHERE token = ?1 AND enabled = 1")
        .bind(&[token.into()])?
        .all()
        .await?;
    let rows: Vec<serde_json::Value> = res.results()?;
    Ok(!rows.is_empty())
}

fn secret(env: &Env) -> String {
    env.var("SESSION_SECRET")
        .map(|v| v.to_string())
        .unwrap_or_else(|_| "dev-only-insecure-session-secret".to_string())
}

fn seal(env: &Env, plaintext: &[u8]) -> Result<String> {
    let key = hmac_key(env).map_err(|e| ApiError::Worker(e.to_string()))?;
    let encoded = b64(plaintext);
    let sig = hmac(&key, encoded.as_bytes());
    Ok(format!("{encoded}.{sig}"))
}

fn open(env: &Env, sealed: &str) -> Option<Vec<u8>> {
    let (encoded, sig) = sealed.rsplit_once('.')?;
    let key = hmac_key(env).ok()?;
    let expect = hmac(&key, encoded.as_bytes());
    if !constant_time_eq(sig.as_bytes(), expect.as_bytes()) {
        return None;
    }
    unb64(encoded)
}

fn hmac_key(env: &Env) -> Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    hasher.update(secret(env).as_bytes());
    Ok(hasher.finalize().into())
}

fn hmac(key: &[u8; 32], msg: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(key);
    h.update(msg);
    hex(&h.finalize())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(T[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(T[n as usize & 63] as char);
        }
    }
    out
}

fn unb64(s: &str) -> Option<Vec<u8>> {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let idx = |c: u8| T.iter().position(|&t| t == c).map(|p| p as u32);
    let mut acc = 0u32;
    let mut bits = 0u32;
    let mut out = Vec::new();
    for c in s.bytes() {
        acc = (acc << 6) | idx(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}
