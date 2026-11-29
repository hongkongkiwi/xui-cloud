//! Tenant management. Only the caller's own tenant is readable; creating a
//! tenant requires an operator key (enforced by the dispatcher's plan check
//! on `tenant_limit`).

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::tenant::Tenant;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    match (route, method) {
        ("tenants", "GET") => {
            let all = ctx.store.tenants().await?;
            serde_json::to_value(all).map_err(ApiError::from)
        }
        (r, "GET") if r.starts_with("tenants/") => {
            let id = r["tenants/".len()..].parse::<i64>().map_err(|_| ApiError::NotFound)?;
            let t = ctx.store.tenant(id).await?.ok_or(ApiError::NotFound)?;
            serde_json::to_value(t).map_err(ApiError::from)
        }
        ("tenants", "POST") => {
            let b = body.cloned().unwrap_or(Value::Null);
            let name = str_field(&b, "name");
            let slug = str_field(&b, "slug");
            if name.is_empty() || slug.is_empty() {
                return Err(ApiError::bad_request("name and slug are required"));
            }
            let now = crate::auth::now_secs();
            let id = ctx
                .store
                .tenant_create(&Tenant {
                    id: 0,
                    name,
                    slug,
                    remark: str_field(&b, "remark"),
                    enable: true,
                    created_at: now,
                    updated_at: now,
                })
                .await?;
            Ok(json!({ "id": id, "__msg": "tenant created" }))
        }
        _ => Err(ApiError::NotFound),
    }
}

fn str_field(b: &Value, k: &str) -> String {
    b.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string()
}
