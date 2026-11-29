//! Quota enforcement and proration.
//!
//! Every mutating handler calls one of the `check_*` functions, so the paid
//! service has exactly one rule for "is this allowed on this plan".

use crate::error::ApiError;
use crate::models::{Client, Totals};
use crate::tenant::Plan;

/// Result of a quota check, so callers can report what blocked an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quota {
    Ok,
    Exceeded {
        resource: &'static str,
        limit: i64,
        current: i64,
    },
}

impl Quota {
    pub fn into_result(self) -> Result<(), ApiError> {
        match self {
            Quota::Ok => Ok(()),
            Quota::Exceeded {
                resource,
                limit,
                current,
            } => Err(ApiError::Conflict(format!(
                "plan limit reached for {resource}: {current}/{limit}"
            ))),
        }
    }
}

/// Check a single resource against a plan limit (`0` = unlimited).
pub fn check(plan: &Plan, resource: &'static str, limit: i64, current: i64) -> Quota {
    if plan.allows(limit, current) {
        Quota::Ok
    } else {
        Quota::Exceeded {
            resource,
            limit,
            current,
        }
    }
}

/// Check tenant counts against the plan.
pub fn check_totals(plan: &Plan, totals: &Totals, tenant_count: i64) -> Quota {
    let checks = [
        check(plan, "nodes", plan.node_limit, totals.nodes),
        check(plan, "inbounds", plan.inbound_limit, totals.inbound),
        check(plan, "clients", plan.client_limit, totals.client),
        check(plan, "tenants", plan.tenant_limit, tenant_count),
    ];
    checks
        .into_iter()
        .find(|q| *q != Quota::Ok)
        .unwrap_or(Quota::Ok)
}

/// Whether an additional client is allowed.
pub fn can_add_client(plan: &Plan, current_clients: i64) -> Quota {
    check(plan, "clients", plan.client_limit, current_clients)
}

/// Whether a client's requested traffic fits the plan's traffic envelope.
pub fn check_client_traffic(plan: &Plan, client: &Client, used_bytes: i64) -> Quota {
    if plan.traffic_bytes == 0 {
        return Quota::Ok;
    }
    let requested = client.total_gb.saturating_mul(1024 * 1024 * 1024);
    if requested == 0 {
        return Quota::Ok;
    }
    if requested.saturating_add(used_bytes) > plan.traffic_bytes {
        return Quota::Exceeded {
            resource: "traffic",
            limit: plan.traffic_bytes,
            current: requested.saturating_add(used_bytes),
        };
    }
    Quota::Ok
}

/// Days remaining in a subscription, floored at zero.
pub fn days_left(end_at: i64, now: i64) -> i64 {
    if end_at <= now {
        return 0;
    }
    (end_at - now + 86_399) / 86_400
}

/// Prorated charge in cents for the remaining days of a period.
pub fn prorate(price_cents: i64, period_days: i64, days_left: i64) -> i64 {
    if period_days <= 0 {
        return price_cents;
    }
    let clamped = days_left.clamp(0, period_days);
    (price_cents as i128 * clamped as i128 / period_days as i128) as i64
}
