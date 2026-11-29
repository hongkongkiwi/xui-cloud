//! Tenancy and billing models.
//!
//! A hostel (or any operator) is a `tenant`. It owns nodes and clients and is
//! billed through a `plan`. Quotas on the plan are what separate a paid
//! service from a single-user panel.

use serde::{Deserialize, Serialize};

/// Billing interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interval {
    Monthly,
    Quarterly,
    Yearly,
}

impl Interval {
    pub fn months(&self) -> i64 {
        match self {
            Interval::Monthly => 1,
            Interval::Quarterly => 3,
            Interval::Yearly => 12,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Interval::Monthly => "monthly",
            Interval::Quarterly => "quarterly",
            Interval::Yearly => "yearly",
        }
    }
}

/// A tenant: one customer of the panel.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tenant {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub remark: String,
    pub enable: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A user bound to exactly one tenant.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TenantUser {
    pub id: i64,
    pub tenant_id: i64,
    pub username: String,
    pub role: String,
    pub created_at: i64,
}

/// A billable plan. Limits are inclusive maxima; `0` means unlimited.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub price_cents: i64,
    pub currency: String,
    pub interval: String,
    pub traffic_bytes: i64,
    pub client_limit: i64,
    pub inbound_limit: i64,
    pub node_limit: i64,
    pub tenant_limit: i64,
    pub enable: bool,
    pub created_at: i64,
}

impl Plan {
    /// Whether a numeric limit permits `current` (0 = unlimited).
    pub fn allows(&self, limit: i64, current: i64) -> bool {
        limit == 0 || current < limit
    }
}

/// An active or historical subscription.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: i64,
    pub tenant_id: i64,
    pub plan_id: i64,
    pub status: String,
    pub start_at: i64,
    pub end_at: i64,
    pub auto_renew: bool,
    pub created_at: i64,
}

/// An invoice for one billing period.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invoice {
    pub id: i64,
    pub tenant_id: i64,
    pub subscription_id: i64,
    pub amount_cents: i64,
    pub currency: String,
    pub status: String,
    pub period_start: i64,
    pub period_end: i64,
    pub paid_at: i64,
    pub created_at: i64,
}

/// Metered usage for one period, so overage is auditable.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSnapshot {
    pub id: i64,
    pub tenant_id: i64,
    pub period_start: i64,
    pub period_end: i64,
    pub traffic_up: i64,
    pub traffic_down: i64,
    pub clients: i64,
    pub inbounds: i64,
    pub nodes: i64,
}

impl UsageSnapshot {
    pub fn traffic_total(&self) -> i64 {
        self.traffic_up.saturating_add(self.traffic_down)
    }
}

/// A hashed API key; only the prefix is ever returned to a client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKey {
    pub id: i64,
    pub tenant_id: i64,
    pub name: String,
    pub prefix: String,
    pub scope: String,
    pub enabled: bool,
    pub created_at: i64,
    pub last_used_at: i64,
}
