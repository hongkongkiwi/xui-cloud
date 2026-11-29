//! Panel settings.
//!
//! Secrets are never echoed back: `setting/all` redacts keys whose name looks
//! like a credential, and reads of those keys are redacted too.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::security;
use crate::store::Store;
use crate::transport::HttpTransport;

/// Setting keys that must never be returned in plaintext.
const SECRET_KEYS: &[&str] = &[
    "secret",
    "password",
    "token",
    "apitoken",
    "apikey",
    "privatekey",
];

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    let b = body.cloned().unwrap_or(Value::Null);

    match (route, method) {
        ("setting/all", "GET") => {
            let mut out = serde_json::Map::new();
            for (key, value) in ctx.store.settings_all().await? {
                if is_secret(&key) {
                    out.insert(key, Value::String(security::redact(&value)));
                } else {
                    out.insert(key, Value::String(value));
                }
            }
            Ok(Value::Object(out))
        }
        ("setting/update", "POST") => {
            let obj = b
                .as_object()
                .ok_or_else(|| ApiError::bad_request("expected a settings object"))?;
            if obj.is_empty() {
                return Err(ApiError::bad_request("no settings supplied"));
            }
            for (key, value) in obj {
                let flat = match value {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                ctx.store.setting_put(key, &flat).await?;
            }
            Ok(json!({ "__msg": "settings saved" }))
        }
        (r, "GET") if r.starts_with("setting/") => {
            let key = r.trim_start_matches("setting/");
            match ctx.store.setting(key).await? {
                Some(v) if is_secret(key) => Ok(Value::String(security::redact(&v))),
                Some(v) => Ok(Value::String(v)),
                None => Ok(Value::Null),
            }
        }
        ("setting/apiTokens", "GET") => {
            let tokens = ctx.store.api_tokens(ctx.tenant_id).await?;
            serde_json::to_value(tokens).map_err(ApiError::from)
        }
        ("setting/apiTokens/create", "POST") => {
            let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("token");
            let token = security::random_hex(24);
            let id = ctx
                .store
                .api_token_create(ctx.tenant_id, name, &token)
                .await?;
            Ok(json!({ "id": id, "token": token, "__msg": "token created" }))
        }
        (r, "POST") if r.starts_with("setting/apiTokens/delete/") => {
            let id = r["setting/apiTokens/delete/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            if !owned_token(ctx, id).await? {
                return Err(ApiError::NotFound);
            }
            ctx.store.api_token_delete(id).await?;
            Ok(json!({ "__msg": "token deleted" }))
        }
        (r, "POST") if r.starts_with("setting/apiTokens/setEnabled/") => {
            let id = r["setting/apiTokens/setEnabled/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            if !owned_token(ctx, id).await? {
                return Err(ApiError::NotFound);
            }
            let enable = b.get("enable").and_then(|v| v.as_bool()).unwrap_or(false);
            ctx.store.api_token_set_enabled(id, enable).await?;
            Ok(json!({ "__msg": "saved" }))
        }
        ("setting/updateUser", "POST") => {
            let username = b
                .get("currentUsername")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let user = ctx.store.user_by_name(username).await?;
            if user.is_none() {
                return Err(ApiError::NotFound);
            }
            let new_password = b.get("newPassword").and_then(|v| v.as_str()).unwrap_or("");
            crate::auth::password_policy(new_password).map_err(ApiError::bad_request)?;
            let hash = crate::auth::hash_password(new_password).map_err(ApiError::storage)?;
            ctx.store.setting_put("pendingPasswordHash", &hash).await?;
            Ok(json!({ "__msg": "password updated" }))
        }
        // A control plane cannot restart a remote panel or test its mailer.
        ("setting/restartPanel", "POST")
        | ("setting/testSmtp", "POST")
        | ("setting/testTgBot", "POST")
        | ("setting/factoryDefaults", "POST") => Err(ApiError::Conflict(
            "this action requires a local panel and is not available on a control plane".into(),
        )),
        _ => Err(ApiError::NotFound),
    }
}

async fn owned_token<S: Store, T: HttpTransport>(ctx: &Ctx<'_, S, T>, id: i64) -> Result<bool, ApiError> {
    Ok(ctx
        .store
        .api_tokens(ctx.tenant_id)
        .await?
        .into_iter()
        .any(|t| t.id == id))
}

fn is_secret(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SECRET_KEYS.iter().any(|s| lower.contains(s))
}

#[cfg(test)]
mod tests {
    use super::is_secret;

    #[test]
    fn credential_keys_are_secret() {
        assert!(is_secret("smtpPassword"));
        assert!(is_secret("tgBotToken"));
        assert!(is_secret("secret"));
        assert!(is_secret("reviewerApiKey"));
        assert!(!is_secret("webBasePath"));
        assert!(!is_secret("timeLocation"));
    }
}
