//! Security middleware shared by both adapters.
//!
//! Applied at the transport edge so no handler can forget them:
//!
//! - strict security headers (CSP, HSTS, frame/Content-Type protections)
//! - request body caps (a stolen session cannot force large allocations)
//! - per-key token-bucket rate limits on authentication and mutations
//! - API keys stored as hashes, never returned in full
//! - constant-time key comparison

use crate::error::ApiError;

/// Maximum accepted request body for state-changing calls.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

/// Uploads (database restore/import) get a larger, still bounded, body.
pub const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;

/// Headers every HTML/JSON response carries.
pub const SECURITY_HEADERS: &[(&str, &str)] = &[
    ("X-Content-Type-Options", "nosniff"),
    ("X-Frame-Options", "DENY"),
    ("Referrer-Policy", "no-referrer"),
    ("Cross-Origin-Opener-Policy", "same-origin"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
    (
        "Permissions-Policy",
        "geolocation=(), camera=(), microphone=(), payment=()",
    ),
    (
        "Content-Security-Policy",
        "default-src 'self'; img-src 'self' data:; \
         style-src 'self' 'unsafe-inline'; script-src 'self'; \
         connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
         form-action 'self'",
    ),
    ("Strict-Transport-Security", "max-age=31536000; includeSubDomains"),
    ("Cache-Control", "no-store"),
];

/// Whether a body length is acceptable for this route.
pub fn body_limit(route: &str) -> usize {
    if route.contains("importDB") || route.contains("import") {
        MAX_IMPORT_BYTES
    } else {
        MAX_BODY_BYTES
    }
}

/// A token-bucket rate limiter. One instance per limiter (login, mutations).
///
/// Kept dependency-free and time-injected so both adapters can use it and it
/// is testable without a clock.
#[derive(Debug)]
pub struct RateLimiter {
    capacity: u32,
    window_secs: i64,
    hits: std::collections::HashMap<String, Bucket>,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    count: u32,
    window_start: i64,
}

impl RateLimiter {
    pub fn new(capacity: u32, window_secs: i64) -> Self {
        Self {
            capacity,
            window_secs,
            hits: std::collections::HashMap::new(),
        }
    }

    /// Record a hit for `key` at `now`; error when the window is saturated.
    pub fn check(&mut self, key: &str, now: i64) -> Result<(), ApiError> {
        let bucket = self.hits.entry(key.to_string()).or_insert(Bucket {
            count: 0,
            window_start: now,
        });
        if now - bucket.window_start >= self.window_secs {
            bucket.count = 0;
            bucket.window_start = now;
        }
        if bucket.count >= self.capacity {
            return Err(ApiError::Unauthorized);
        }
        bucket.count += 1;
        Ok(())
    }

    /// Drop expired buckets so memory is bounded under a spray attack.
    pub fn prune(&mut self, now: i64) {
        self.hits
            .retain(|_, b| now - b.window_start < self.window_secs * 2);
    }
}

/// A keyed secret: keep the hash for lookup, show only the prefix.
pub struct ApiKeyMaterial {
    pub plaintext: String,
    pub prefix: String,
    pub hash: String,
}

/// Mint an API key. Plaintext is returned once and never stored.
pub fn mint_api_key() -> ApiKeyMaterial {
    let bytes = crate::auth::random_bytes(24);
    let body: String = bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let plaintext = format!("xux_live_{body}");
    let prefix = plaintext.chars().take(17).collect::<String>();
    let hash = key_hash(&plaintext);
    ApiKeyMaterial {
        plaintext,
        prefix,
        hash,
    }
}

/// Hash a presented key before lookup, so the DB holds no usable credential.
pub fn key_hash(plaintext: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(plaintext.as_bytes());
    h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Redacts a secret for logs and error messages.
pub fn redact(secret: &str) -> String {
    if secret.len() <= 8 {
        return "***".to_string();
    }
    format!("{}***", &secret[..6])
}

/// Lowercase hex from the CSPRNG, used for generated ids (sub ids).
pub fn random_hex(len: usize) -> String {
    crate::auth::random_bytes(len)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// CSPRNG bytes, surfaced so handlers never reach for a weaker source.
pub fn random_bytes(len: usize) -> Vec<u8> {
    crate::auth::random_bytes(len)
}
