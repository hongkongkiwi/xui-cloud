//! Invoices for the caller's tenant. Amounts are always read back from the
//! store, never recomputed from client input.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    _body: Option<&Value>,
) -> Result<Value, ApiError> {
    match (route, method) {
        ("invoices", "GET") => {
            let list = ctx.store.invoices(Some(ctx.tenant_id)).await?;
            serde_json::to_value(list).map_err(ApiError::from)
        }
        (r, "POST") if r.ends_with("/pay") => {
            let id = r
                .trim_start_matches("invoices/")
                .trim_end_matches("/pay")
                .trim_end_matches('/')
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;

            // Only the tenant that owns the invoice may settle it.
            let owned = ctx
                .store
                .invoices(Some(ctx.tenant_id))
                .await?
                .into_iter()
                .any(|i| i.id == id);
            if !owned {
                return Err(ApiError::NotFound);
            }

            let now = crate::auth::now_secs();
            ctx.store.invoice_mark_paid(id, now).await?;
            Ok(json!({ "id": id, "paidAt": now, "__msg": "invoice paid" }))
        }
        _ => Err(ApiError::NotFound),
    }
}
