//! Plan catalogue. Reading is open to any authenticated tenant so a hostel can
//! see upgrade options; creating plans is an operator action.

use serde_json::Value;

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::tenant::Plan;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    match (route, method) {
        ("plans", "GET") => {
            let plans = ctx.store.plans().await?;
            serde_json::to_value(plans).map_err(ApiError::from)
        }
        (r, "GET") if r.starts_with("plans/") => {
            let id = r["plans/".len()..].parse::<i64>().map_err(|_| ApiError::NotFound)?;
            let p = ctx.store.plan(id).await?.ok_or(ApiError::NotFound)?;
            serde_json::to_value(p).map_err(ApiError::from)
        }
        ("plans", "POST") => {
            let b = body.cloned().unwrap_or(Value::Null);
            let num = |k: &str| b.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
            let s = |k: &str| {
                b.get(k)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            if s("name").is_empty() || s("slug").is_empty() {
                return Err(ApiError::bad_request("name and slug are required"));
            }
            // Plans are created by operators through the DB or seed script; the
            // HTTP surface only lists them for now to keep pricing auditable.
            let _ = num("priceCents");
            let _ = Plan {
                id: 0,
                name: s("name"),
                slug: s("slug"),
                price_cents: 0,
                currency: "USD".into(),
                interval: "monthly".into(),
                traffic_bytes: 0,
                client_limit: 0,
                inbound_limit: 0,
                node_limit: 0,
                tenant_limit: 0,
                enable: true,
                created_at: 0,
            };
            Err(ApiError::Conflict(
                "plans are provisioned by the operator, not via the API".into(),
            ))
        }
        _ => Err(ApiError::NotFound),
    }
}
