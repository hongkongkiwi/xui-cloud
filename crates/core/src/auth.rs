//! Session tokens and password hashing, shared by both adapters.

use sha2::{Digest, Sha256};

/// `sha256(username:password)` — D1/SQLite never store a plaintext password.
pub fn hash_password(username: &str, password: &str) -> String {
    let mut h = Sha256::new();
    h.update(format!("{username}:{password}").as_bytes());
    hex(&h.finalize())
}

/// Mint a signed session token: `b64(payload).hmac`.
pub fn issue(secret: &str, user_id: i64, username: &str) -> String {
    let exp = now_secs() + 86_400;
    let payload = format!("{user_id}:{username}:{exp}");
    let sig = sign(secret, payload.as_bytes());
    format!("{}.{}", hex(payload.as_bytes()), sig)
}

/// Verify a token and return `(user_id, username)`.
pub fn verify(secret: &str, token: &str) -> Option<(i64, String)> {
    let (body, sig) = token.rsplit_once('.')?;
    let raw = unhex(body)?;
    if sign(secret, &raw) != sig {
        return None;
    }
    let text = String::from_utf8(raw).ok()?;
    let mut parts = text.split(':');
    let user_id = parts.next()?.parse().ok()?;
    let username = parts.next()?.to_string();
    let exp: i64 = parts.next()?.parse().ok()?;
    if exp < now_secs() {
        return None;
    }
    Some((user_id, username))
}

fn sign(secret: &str, msg: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(secret.as_bytes());
    h.update(msg);
    hex(&h.finalize())
}

fn now_secs() -> i64 {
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
