//! Subscription lifecycle and invoicing.
//!
//! Subscribing invoices the first period immediately so a tenant cannot obtain
//! capacity without a corresponding payable record.

use serde_json::{json, Value};

use crate::billing;
use crate::error::ApiError;
use crate::handlers::billing::plan_for;
use crate::routes::Ctx;
use crate::store::Store;
use crate::tenant::{Interval, Invoice, Subscription};
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    let tenant_id = ctx.tenant_id;
    match (route, method) {
        ("subscriptions", "GET") => {
            match ctx.store.subscription_for(tenant_id).await? {
                Some(sub) => {
                    let plan = ctx.store.plan(sub.plan_id).await?;
                    let days = billing::days_left(sub.end_at, crate::auth::now_secs());
                    Ok(json!({ "subscription": sub, "plan": plan, "daysLeft": days }))
                }
                None => Ok(json!({ "subscription": Value::Null, "plan": plan_for(ctx, tenant_id).await?, "daysLeft": 0 })),
            }
        }
        ("subscriptions", "POST") => {
            let b = body.cloned().unwrap_or(Value::Null);
            let plan_id = b
                .get("planId")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| ApiError::bad_request("planId is required"))?;
            let plan = ctx.store.plan(plan_id).await?.ok_or(ApiError::NotFound)?;
            if !plan.enable {
                return Err(ApiError::Conflict("plan is not available".into()));
            }

            let interval = match plan.interval.as_str() {
                "quarterly" => Interval::Quarterly,
                "yearly" => Interval::Yearly,
                _ => Interval::Monthly,
            };
            let now = crate::auth::now_secs();
            let days = 30 * interval.months();
            let start = now;
            let end = now + days * 86_400;

            let id = ctx
                .store
                .subscription_create(&Subscription {
                    id: 0,
                    tenant_id,
                    plan_id,
                    status: "active".into(),
                    start_at: start,
                    end_at: end,
                    auto_renew: true,
                    created_at: now,
                })
                .await?;

            // Bill the first period so capacity always has a payable record.
            let invoice_id = ctx
                .store
                .invoice_create(&Invoice {
                    id: 0,
                    tenant_id,
                    subscription_id: id,
                    amount_cents: plan.price_cents,
                    currency: plan.currency.clone(),
                    status: "open".into(),
                    period_start: start,
                    period_end: end,
                    paid_at: 0,
                    created_at: now,
                })
                .await?;

            Ok(json!({
                "subscriptionId": id,
                "invoiceId": invoice_id,
                "amountCents": plan.price_cents,
                "currency": plan.currency,
                "periodEnd": end,
                "__msg": "subscribed"
            }))
        }
        _ => Err(ApiError::NotFound),
    }
}
