//! Plan lookup and quota helpers shared by handlers.

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::tenant::Plan;
use crate::transport::HttpTransport;

/// The plan the tenant is currently subscribed to. Falls back to a zero-cost
/// unlimited plan when the operator has not set one up yet, so a fresh
/// deployment is usable before billing is configured.
pub async fn plan_for<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
) -> Result<Plan, ApiError> {
    let sub = ctx.store.subscription_for(tenant_id).await?;
    let Some(sub) = sub else {
        return Ok(unlimited());
    };
    ctx.store.plan(sub.plan_id).await?.ok_or_else(|| {
        ApiError::storage(format!("subscription references missing plan {}", sub.plan_id))
    })
}

/// The plan limits applied to a tenant, or unlimited when unsubscribed.
pub fn unlimited() -> Plan {
    Plan {
        id: 0,
        name: "unlimited".into(),
        slug: "unlimited".into(),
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
    }
}
