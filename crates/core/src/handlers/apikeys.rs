//! API key management. Plaintext is returned once; readback is prefix-only.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::security;
use crate::store::Store;
use crate::tenant::ApiKey;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    match (route, method) {
        ("apikeys", "GET") => {
            let keys = ctx.store.api_keys(ctx.tenant_id).await?;
            let views: Vec<_> = keys
                .iter()
                .map(|k| {
                    json!({
                        "id": k.id,
                        "name": k.name,
                        "prefix": k.prefix,
                        "scope": k.scope,
                        "enabled": k.enabled,
                        "createdAt": k.created_at,
                        "lastUsedAt": k.last_used_at,
                    })
                })
                .collect();
            Ok(Value::Array(views))
        }
        ("apikeys", "POST") => {
            let b = body.cloned().unwrap_or(Value::Null);
            let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("key");
            let scope = match b.get("scope").and_then(|v| v.as_str()) {
                Some("mcp") => "mcp",
                _ => "api",
            };

            let material = security::mint_api_key();
            let id = ctx
                .store
                .api_key_create(
                    &ApiKey {
                        id: 0,
                        tenant_id: ctx.tenant_id,
                        name: name.to_string(),
                        prefix: material.prefix.clone(),
                        scope: scope.to_string(),
                        enabled: true,
                        created_at: crate::auth::now_secs(),
                        last_used_at: 0,
                    },
                    &material.hash,
                )
                .await?;

            // The only time the plaintext is ever returned.
            Ok(json!({
                "id": id,
                "prefix": material.prefix,
                "scope": scope,
                "key": material.plaintext,
                "__msg": "store this key now; it cannot be shown again"
            }))
        }
        (r, "DELETE") if r.starts_with("apikeys/") => {
            let id = r["apikeys/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            // Revoke only within the caller's tenant.
            let owned = ctx
                .store
                .api_keys(ctx.tenant_id)
                .await?
                .into_iter()
                .any(|k| k.id == id);
            if !owned {
                return Err(ApiError::NotFound);
            }
            ctx.store.api_key_revoke(id).await?;
            Ok(json!({ "id": id, "__msg": "key revoked" }))
        }
        _ => Err(ApiError::NotFound),
    }
}
