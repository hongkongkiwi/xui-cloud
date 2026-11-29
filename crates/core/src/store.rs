//! Persistence seam.
//!
//! Implemented by `xui-worker` (Cloudflare D1) and `xui-server` (SQLite).
//! Everything the panel does to the database goes through this trait, so the
//! two targets share one behavior and one set of route handlers.

use async_trait::async_trait;

use crate::error::ApiError;
use crate::models::*;
use crate::tenant::*;

#[async_trait]
pub trait Store: Send + Sync {
    /// Whether the store is reachable and migrated.
    async fn ping(&self) -> Result<(), ApiError>;

    // --- nodes ---
    async fn nodes(&self) -> Result<Vec<Node>, ApiError>;
    async fn node(&self, id: i64) -> Result<Option<Node>, ApiError>;
    async fn node_create(&self, n: &Node) -> Result<i64, ApiError>;
    async fn node_update(&self, n: &Node) -> Result<(), ApiError>;
    async fn node_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn node_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError>;
    async fn node_apply_heartbeat(&self, id: i64, p: &HeartbeatPatch) -> Result<(), ApiError>;
    async fn node_mark_offline(&self, id: i64, err: &str) -> Result<(), ApiError>;

    // --- inbounds ---
    async fn inbounds(&self, node_id: Option<i64>, offset: i64, limit: i64) -> Result<(Vec<Inbound>, i64), ApiError>;
    async fn inbound(&self, id: i64) -> Result<Option<Inbound>, ApiError>;
    async fn inbound_create(&self, ib: &Inbound) -> Result<i64, ApiError>;
    async fn inbound_update(&self, ib: &Inbound) -> Result<(), ApiError>;
    async fn inbound_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn inbound_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError>;

    // --- clients ---
    async fn clients(&self, search: &str, offset: i64, limit: i64) -> Result<(Vec<Client>, i64), ApiError>;
    async fn client(&self, email: &str) -> Result<Option<Client>, ApiError>;
    async fn client_create(&self, c: &Client) -> Result<(), ApiError>;
    async fn client_update(&self, c: &Client) -> Result<(), ApiError>;
    async fn client_delete(&self, email: &str) -> Result<(), ApiError>;
    async fn client_attach(&self, email: &str, inbound_id: i64) -> Result<(), ApiError>;
    async fn client_detach(&self, email: &str, inbound_id: i64) -> Result<(), ApiError>;
    async fn client_inbound_ids(&self, email: &str) -> Result<Vec<i64>, ApiError>;

    // --- client traffic ---
    async fn client_traffics(&self, inbound_id: Option<i64>) -> Result<Vec<ClientTraffic>, ApiError>;
    async fn client_traffic(&self, email: &str) -> Result<Option<ClientTraffic>, ApiError>;
    async fn client_traffic_put(&self, t: &ClientTraffic) -> Result<(), ApiError>;
    async fn client_traffic_reset(&self, email: &str) -> Result<(), ApiError>;

    // --- hosts & groups ---
    async fn hosts(&self) -> Result<Vec<Host>, ApiError>;
    async fn host_create(&self, h: &Host) -> Result<i64, ApiError>;
    async fn host_update(&self, h: &Host) -> Result<(), ApiError>;
    async fn host_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn groups(&self) -> Result<Vec<ClientGroup>, ApiError>;
    async fn group_create(&self, g: &ClientGroup) -> Result<i64, ApiError>;
    async fn group_delete(&self, id: i64) -> Result<(), ApiError>;

    // --- settings & tokens & users ---
    async fn setting(&self, key: &str) -> Result<Option<String>, ApiError>;
    async fn setting_put(&self, key: &str, value: &str) -> Result<(), ApiError>;
    async fn settings_all(&self) -> Result<Vec<(String, String)>, ApiError>;
    async fn user_by_name(&self, username: &str) -> Result<Option<UserRow>, ApiError>;
    async fn user_count(&self) -> Result<i64, ApiError>;
    async fn api_tokens(&self) -> Result<Vec<ApiToken>, ApiError>;
    async fn api_token_valid(&self, token: &str) -> Result<bool, ApiError>;
    async fn api_token_create(&self, name: &str, token: &str) -> Result<i64, ApiError>;
    async fn api_token_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn api_token_set_enabled(&self, id: i64, enabled: bool) -> Result<(), ApiError>;

    // --- dashboard ---
    async fn totals(&self) -> Result<Totals, ApiError>;

    async fn tenant_totals(&self, tenant_id: i64) -> Result<Totals, ApiError>;

    // --- tenancy ---
    async fn tenants(&self) -> Result<Vec<Tenant>, ApiError>;
    async fn tenant(&self, id: i64) -> Result<Option<Tenant>, ApiError>;
    async fn tenant_create(&self, t: &Tenant) -> Result<i64, ApiError>;
    async fn tenant_update(&self, t: &Tenant) -> Result<(), ApiError>;

    // --- plans & subscriptions ---
    async fn plans(&self) -> Result<Vec<Plan>, ApiError>;
    async fn plan(&self, id: i64) -> Result<Option<Plan>, ApiError>;
    async fn subscription_for(&self, tenant_id: i64) -> Result<Option<Subscription>, ApiError>;
    async fn subscription_create(&self, s: &Subscription) -> Result<i64, ApiError>;
    async fn subscription_update(&self, s: &Subscription) -> Result<(), ApiError>;

    // --- invoices & usage ---
    async fn invoices(&self, tenant_id: Option<i64>) -> Result<Vec<Invoice>, ApiError>;
    async fn invoice_create(&self, i: &Invoice) -> Result<i64, ApiError>;
    async fn invoice_mark_paid(&self, id: i64, paid_at: i64) -> Result<(), ApiError>;
    async fn usage_for(&self, tenant_id: i64, period_start: i64) -> Result<Option<UsageSnapshot>, ApiError>;
    async fn usage_put(&self, u: &UsageSnapshot) -> Result<(), ApiError>;

    // --- api keys ---
    async fn api_keys(&self, tenant_id: i64) -> Result<Vec<ApiKey>, ApiError>;
    async fn api_key_create(&self, key: &ApiKey, hash: &str) -> Result<i64, ApiError>;
    async fn api_key_resolve(&self, hash: &str) -> Result<Option<ApiKey>, ApiError>;
    async fn api_key_revoke(&self, id: i64) -> Result<(), ApiError>;
    async fn api_key_touch(&self, id: i64, at: i64) -> Result<(), ApiError>;
}

/// A panel user as stored; the password is `sha256(username:password)`.
#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: i64,
    pub tenant_id: i64,
    pub username: String,
    pub password: String,
    pub login_epoch: i64,
}
