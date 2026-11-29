//! Persistence seam.
//!
//! Implemented by `xui-worker` (Cloudflare D1) and `xui-server` (SQLite).
//!
//! Tenant isolation is structural: every operational method takes a
//! `tenant_id`, so forgetting the filter is a compile error rather than a
//! silent cross-tenant read.


use crate::error::ApiError;
use crate::models::*;
use crate::tenant::*;

// Workers run single-threaded wasm, so D1/fetch futures are not `Send`.
// Keyed on the target rather than a cargo feature: features unify across a
// workspace build and would leak the relaxation into the native server.
// Workers run single-threaded wasm where D1/fetch futures are not `Send`.
// Keyed on the target (not a cargo feature) so a workspace build cannot
// leak the relaxation into the native server.
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
pub trait Store: Send + Sync {
    /// Whether the store is reachable and migrated.
    async fn ping(&self) -> Result<(), ApiError>;

    // --- nodes (tenant-scoped) ---
    async fn nodes(&self) -> Result<Vec<Node>, ApiError>;
    async fn nodes_for(&self, tenant_id: i64) -> Result<Vec<Node>, ApiError>;
    async fn node(&self, id: i64) -> Result<Option<Node>, ApiError>;
    async fn node_create(&self, n: &Node) -> Result<i64, ApiError>;
    async fn node_update(&self, n: &Node) -> Result<(), ApiError>;
    async fn node_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn node_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError>;
    async fn node_apply_heartbeat(&self, id: i64, p: &HeartbeatPatch) -> Result<(), ApiError>;
    async fn node_mark_offline(&self, id: i64, err: &str) -> Result<(), ApiError>;

    // --- inbounds ---
    async fn inbounds(
        &self,
        tenant_id: i64,
        node_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<(Vec<Inbound>, i64), ApiError>;
    async fn inbound(&self, id: i64) -> Result<Option<Inbound>, ApiError>;
    async fn inbound_create(&self, ib: &Inbound) -> Result<i64, ApiError>;
    async fn inbound_update(&self, ib: &Inbound) -> Result<(), ApiError>;
    async fn inbound_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn inbound_set_enable(&self, id: i64, enable: bool) -> Result<(), ApiError>;

    // --- clients ---
    async fn clients(
        &self,
        tenant_id: i64,
        search: &str,
        offset: i64,
        limit: i64,
    ) -> Result<(Vec<Client>, i64), ApiError>;
    async fn client(&self, tenant_id: i64, email: &str) -> Result<Option<Client>, ApiError>;
    /// Resolve a client by its subscription id (`Client::sub_id`), tenant-scoped.
    async fn client_by_sub_id(
        &self,
        tenant_id: i64,
        sub_id: &str,
    ) -> Result<Option<Client>, ApiError>;
    async fn client_create(&self, tenant_id: i64, c: &Client) -> Result<(), ApiError>;
    async fn client_update(&self, tenant_id: i64, c: &Client) -> Result<(), ApiError>;
    async fn client_delete(&self, tenant_id: i64, email: &str) -> Result<(), ApiError>;
    async fn client_attach(
        &self,
        tenant_id: i64,
        email: &str,
        inbound_id: i64,
    ) -> Result<(), ApiError>;
    async fn client_detach(
        &self,
        tenant_id: i64,
        email: &str,
        inbound_id: i64,
    ) -> Result<(), ApiError>;
    async fn client_inbound_ids(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<i64>, ApiError>;

    // --- client traffic ---
    async fn client_traffics(
        &self,
        tenant_id: i64,
        inbound_id: Option<i64>,
    ) -> Result<Vec<ClientTraffic>, ApiError>;
    async fn client_traffic(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Option<ClientTraffic>, ApiError>;
    async fn client_traffic_put(&self, t: &ClientTraffic) -> Result<(), ApiError>;
    async fn client_traffic_reset(&self, tenant_id: i64, email: &str) -> Result<(), ApiError>;

    // --- hosts & groups ---
    async fn hosts(&self, tenant_id: i64) -> Result<Vec<Host>, ApiError>;
    async fn host_create(&self, h: &Host) -> Result<i64, ApiError>;
    async fn host_update(&self, h: &Host) -> Result<(), ApiError>;
    async fn host_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn groups(&self, tenant_id: i64) -> Result<Vec<ClientGroup>, ApiError>;
    async fn group_create(&self, g: &ClientGroup) -> Result<i64, ApiError>;
    async fn group_delete(&self, id: i64) -> Result<(), ApiError>;
    async fn group_update(&self, g: &ClientGroup) -> Result<(), ApiError>;

    // --- settings, tokens, users ---
    async fn setting(&self, key: &str) -> Result<Option<String>, ApiError>;
    async fn setting_put(&self, key: &str, value: &str) -> Result<(), ApiError>;
    async fn settings_all(&self) -> Result<Vec<(String, String)>, ApiError>;
    async fn user_by_name(&self, username: &str) -> Result<Option<UserRow>, ApiError>;
    async fn user_count(&self) -> Result<i64, ApiError>;
    async fn api_tokens(&self, tenant_id: i64) -> Result<Vec<ApiToken>, ApiError>;
    async fn api_token_valid(&self, token: &str) -> Result<bool, ApiError>;
    async fn api_token_create(
        &self,
        tenant_id: i64,
        name: &str,
        token: &str,
    ) -> Result<i64, ApiError>;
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
    async fn usage_for(
        &self,
        tenant_id: i64,
        period_start: i64,
    ) -> Result<Option<UsageSnapshot>, ApiError>;
    async fn usage_put(&self, u: &UsageSnapshot) -> Result<(), ApiError>;

    // --- hardware ids, wireguard, ips, reality, balancers ---
    async fn hwids(&self, tenant_id: i64, email: &str) -> Result<Vec<ClientHwid>, ApiError>;
    async fn hwid_add(&self, tenant_id: i64, email: &str, hwid: &str) -> Result<(), ApiError>;
    async fn hwid_delete(&self, tenant_id: i64, email: &str, hwid: &str) -> Result<(), ApiError>;
    async fn hwid_block(
        &self,
        tenant_id: i64,
        email: &str,
        hwid: &str,
        blocked: bool,
    ) -> Result<(), ApiError>;

    async fn wireguard_devices(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<WireguardDevice>, ApiError>;
    async fn wireguard_device_delete(
        &self,
        tenant_id: i64,
        email: &str,
        id: i64,
    ) -> Result<(), ApiError>;

    async fn client_ips(&self, tenant_id: i64, email: &str) -> Result<Vec<ClientIp>, ApiError>;
    async fn client_ips_put(
        &self,
        tenant_id: i64,
        email: &str,
        ip: &str,
        last_seen: i64,
    ) -> Result<(), ApiError>;
    async fn client_ips_clear(&self, tenant_id: i64, email: &str) -> Result<(), ApiError>;

    async fn reality_watchers(&self, tenant_id: i64) -> Result<Vec<RealityWatcher>, ApiError>;
    async fn reality_put(&self, tenant_id: i64, w: &RealityWatcher) -> Result<(), ApiError>;

    async fn sub_balancers(&self, tenant_id: i64) -> Result<Vec<SubBalancer>, ApiError>;
    async fn sub_balancer_put(&self, tenant_id: i64, b: &SubBalancer) -> Result<i64, ApiError>;
    async fn sub_balancer_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError>;

    // --- outbound subscriptions & external links ---
    async fn outbound_subs(&self, tenant_id: i64) -> Result<Vec<OutboundSub>, ApiError>;
    async fn outbound_sub_put(&self, tenant_id: i64, s: &OutboundSub) -> Result<i64, ApiError>;
    async fn outbound_sub_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError>;

    async fn client_external_links(
        &self,
        tenant_id: i64,
        email: &str,
    ) -> Result<Vec<ClientExternalLink>, ApiError>;
    async fn client_external_link_put(
        &self,
        tenant_id: i64,
        email: &str,
        remark: &str,
        url: &str,
    ) -> Result<i64, ApiError>;

    // --- provisioning, dynamic lifecycle, routing ---
    async fn provisions(&self, tenant_id: i64) -> Result<Vec<NodeProvision>, ApiError>;
    async fn provision_for(&self, tenant_id: i64, node_id: i64) -> Result<Option<NodeProvision>, ApiError>;
    async fn provision_put(&self, p: &NodeProvision) -> Result<i64, ApiError>;
    async fn provision_patch(
        &self,
        tenant_id: i64,
        node_id: i64,
        state: &str,
        instance_id: &str,
        last_active: i64,
        last_scale: i64,
        spent_cents: i64,
        last_error: &str,
    ) -> Result<(), ApiError>;
    /// Dynamic provisions due for a lifecycle decision, across all tenants.
    async fn dynamic_provisions_due(&self) -> Result<Vec<NodeProvision>, ApiError>;

    async fn outbound_proxies(&self, tenant_id: i64) -> Result<Vec<OutboundProxy>, ApiError>;
    async fn outbound_proxy_put(&self, p: &OutboundProxy) -> Result<i64, ApiError>;
    async fn outbound_proxy_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError>;

    async fn routing_rules_for(&self, tenant_id: i64, node_id: i64) -> Result<Vec<RoutingRule>, ApiError>;
    async fn routing_rule_put(&self, r: &RoutingRule) -> Result<i64, ApiError>;
    async fn routing_rule_delete(&self, tenant_id: i64, id: i64) -> Result<(), ApiError>;

    // --- api keys ---
    async fn api_keys(&self, tenant_id: i64) -> Result<Vec<ApiKey>, ApiError>;
    async fn api_key_create(&self, key: &ApiKey, hash: &str) -> Result<i64, ApiError>;
    async fn api_key_resolve(&self, hash: &str) -> Result<Option<ApiKey>, ApiError>;
    async fn api_key_revoke(&self, id: i64) -> Result<(), ApiError>;
    async fn api_key_touch(&self, id: i64, at: i64) -> Result<(), ApiError>;
}


/// A panel user as stored; the password is an argon2id PHC string.
#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: i64,
    pub tenant_id: i64,
    pub username: String,
    pub password: String,
    pub login_epoch: i64,
}
