//! Authentication primitives, shared by both adapters.
//!
//! Security posture:
//!
//! - Passwords are hashed with **Argon2id** and a per-password random salt,
//!   stored as a PHC string. Verification is constant-time inside argon2.
//!   Plain SHA-256 (let alone a salted one) is not acceptable for a service
//!   holding user credentials.
//! - Session and API tokens are signed with **HMAC-SHA256**, not
//!   `SHA256(secret ‖ msg)`, which is length-extendable and not a MAC.
//! - Signature comparison uses `subtle::ConstantTimeEq` so token verification
//!   cannot be attacked by timing.
//! - Tokens carry a version prefix and an explicit expiry; unknown versions are
//!   rejected rather than silently downgraded.
//! - Secrets are never logged; `Debug` on the guard types redacts them.

use argon2::password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

/// Session lifetime. Short enough that a stolen cookie expires quickly.
pub const SESSION_TTL_SECS: i64 = 8 * 3600;
const TOKEN_VERSION: &str = "v1";

/// Hash a password with Argon2id and a fresh random salt (PHC string).
pub fn hash_password(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| format!("hash: {e}"))
}

/// Verify a password against a stored PHC hash. Constant-time by construction.
pub fn verify_password(password: &str, stored: &str) -> bool {
    match PasswordHash::new(stored) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Reject a password that cannot be stored responsibly.
pub fn password_policy(password: &str) -> Result<(), String> {
    if password.chars().count() < 12 {
        return Err("password must be at least 12 characters".into());
    }
    if password.chars().count() > 256 {
        return Err("password must be at most 256 characters".into());
    }
    let classes = [
        password.chars().any(|c| c.is_ascii_lowercase()),
        password.chars().any(|c| c.is_ascii_uppercase()),
        password.chars().any(|c| c.is_ascii_digit()),
        password.chars().any(|c| !c.is_ascii_alphanumeric()),
    ];
    if classes.iter().filter(|b| **b).count() < 3 {
        return Err("password must use three of: lower, upper, digit, symbol".into());
    }
    Ok(())
}

/// Mint a session token: `v1.<hex payload>.<hmac>`.
pub fn issue(secret: &str, user_id: i64, tenant_id: i64, username: &str) -> String {
    let exp = now_secs() + SESSION_TTL_SECS;
    let payload = format!("{user_id}:{tenant_id}:{exp}:{username}");
    let sig = sign(secret, payload.as_bytes());
    format!("{TOKEN_VERSION}.{}.{}", hex(payload.as_bytes()), sig)
}

/// A verified session identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub user_id: i64,
    pub tenant_id: i64,
    pub username: String,
    pub exp: i64,
}

/// Verify a token. Returns `None` on any malformed, forged or expired input.
pub fn verify(secret: &str, token: &str) -> Option<Session> {
    let mut parts = token.splitn(3, '.');
    let version = parts.next()?;
    let body = parts.next()?;
    let sig = parts.next()?;
    if version != TOKEN_VERSION {
        return None;
    }

    let raw = unhex(body)?;
    let expected = sign(secret, &raw);
    if sig.as_bytes().ct_eq(expected.as_bytes()).unwrap_u8() != 1 {
        return None;
    }

    let text = String::from_utf8(raw).ok()?;
    let mut fields = text.splitn(4, ':');
    let user_id = fields.next()?.parse().ok()?;
    let tenant_id = fields.next()?.parse().ok()?;
    let exp: i64 = fields.next()?.parse().ok()?;
    let username = fields.next()?.to_string();
    if exp < now_secs() {
        return None;
    }
    Some(Session {
        user_id,
        tenant_id,
        username,
        exp,
    })
}

fn sign(secret: &str, msg: &[u8]) -> String {
    let mut mac = match HmacSha256::new_from_slice(secret.as_bytes()) {
        Ok(m) => m,
        Err(_) => return String::new(),
    };
    mac.update(msg);
    hex(&mac.finalize().into_bytes())
}

/// CSPRNG bytes via the platform RNG (`getrandom`, `wasm_js` on Workers).
pub fn random_bytes(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    if getrandom::fill(&mut buf).is_err() {
        // Never fall back to a predictable stream for secrets.
        panic!("CSPRNG unavailable; refusing to generate a weak secret");
    }
    buf
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
