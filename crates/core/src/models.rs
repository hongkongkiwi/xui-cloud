//! Control-plane models, mirroring 3x-ui's `internal/database/model`.
//!
//! Node-local protocol structures (Xray inbound settings, WireGuard devices,
//! TUIC receipts) stay as opaque JSON here: the control plane stores and
//! forwards them but does not interpret them.

use serde::{Deserialize, Serialize};

pub type Json = serde_json::Value;

/// A managed 3x-ui node. `api_token` is write-only on the wire.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: i64,
    pub tenant_id: i64,
    pub name: String,
    pub remark: String,
    pub scheme: String,
    pub address: String,
    pub port: i64,
    pub base_path: String,
    #[serde(skip_serializing)]
    pub api_token: String,
    pub enable: bool,
    pub allow_private_address: bool,
    pub tls_verify_mode: String,
    pub pinned_cert_sha256: String,
    pub inbound_sync_mode: String,
    pub inbound_tags: Vec<String>,
    pub outbound_tag: String,
    pub guid: String,
    pub status: String,
    pub last_heartbeat: i64,
    pub latency_ms: i64,
    pub xray_version: String,
    pub panel_version: String,
    pub cpu_pct: f64,
    pub mem_pct: f64,
    pub uptime_secs: i64,
    pub net_up: i64,
    pub net_down: i64,
    pub last_error: String,
    pub xray_state: String,
    pub xray_error: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Node {
    /// Public view: the credential becomes a presence flag.
    pub fn view(&self) -> Json {
        let mut v = serde_json::to_value(self).unwrap_or(Json::Null);
        if let Some(o) = v.as_object_mut() {
            o.insert("hasApiToken".into(), Json::Bool(!self.api_token.is_empty()));
        }
        v
    }

    /// Absolute base URL of this node's panel.
    pub fn base_url(&self) -> String {
        let scheme = if self.scheme.is_empty() {
            "https"
        } else {
            &self.scheme
        };
        let base = if self.base_path.is_empty() || self.base_path == "/" {
            String::new()
        } else {
            format!("/{}", self.base_path.trim_matches('/'))
        };
        format!("{}://{}:{}{}", scheme, self.address, self.port, base)
    }
}

/// An inbound as the control plane records it. Settings stay opaque JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inbound {
    pub id: i64,
    pub tenant_id: i64,
    pub user_id: i64,
    pub up: i64,
    pub down: i64,
    pub total: i64,
    pub remark: String,
    pub enable: bool,
    pub expiry_time: i64,
    pub traffic_reset: String,
    pub traffic_reset_day: i64,
    pub last_traffic_reset_time: i64,
    pub listen: String,
    pub port: i64,
    pub protocol: String,
    pub settings: String,
    pub stream_settings: String,
    pub tag: String,
    pub sniffing: String,
    pub node_id: Option<i64>,
    pub sub_sort_index: i64,
    pub exclude_from_sub: bool,
    pub origin_node_guid: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A client identity, mirroring `model.Client`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default)]
    pub security: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
    pub email: String,
    #[serde(default)]
    pub limit_ip: i64,
    #[serde(default)]
    pub total_gb: i64,
    #[serde(default)]
    pub expiry_time: i64,
    #[serde(default = "yes")]
    pub enable: bool,
    #[serde(default)]
    pub tg_id: i64,
    #[serde(default)]
    pub sub_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub reset: i64,
    #[serde(default)]
    pub reset_day: i64,
    #[serde(default)]
    pub reset_weekday: i64,
    #[serde(default)]
    pub reset_max: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

fn yes() -> bool {
    true
}

/// Per-client traffic accounting, mirroring `xray.ClientTraffic`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientTraffic {
    pub id: i64,
    pub tenant_id: i64,
    pub inbound_id: i64,
    pub enable: bool,
    pub email: String,
    pub up: i64,
    pub down: i64,
    pub total: i64,
    pub expiry_time: i64,
    pub reset: i64,
    pub reset_day: i64,
    pub reset_weekday: i64,
    pub reset_max: i64,
    pub reset_count: i64,
    pub last_online: i64,
}

/// A subscription host rule, mirroring `model.Host`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: i64,
    pub tenant_id: i64,
    pub remark: String,
    pub address: String,
    pub port: i64,
    pub path: String,
    pub sni: String,
    pub host: String,
    pub security: String,
    pub tags: Vec<String>,
    pub enable: bool,
}

/// A logical client group.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientGroup {
    pub id: i64,
    pub tenant_id: i64,
    pub name: String,
    pub remark: String,
}

/// A panel API token.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiToken {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    pub created_at: i64,
}

/// Aggregated dashboard counters.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub nodes: i64,
    pub tenants: i64,
    pub inbound: i64,
    pub client: i64,
    pub online: i64,
    pub active: i64,
    pub disabled: i64,
    pub depleted: i64,
    pub traffic_up: i64,
    pub traffic_down: i64,
}

/// Payload pushed from a node during a heartbeat.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HeartbeatPatch {
    pub status: String,
    pub latency_ms: i64,
    pub xray_version: String,
    pub panel_version: String,
    pub cpu_pct: f64,
    pub mem_pct: f64,
    pub uptime_secs: u64,
    pub net_up: u64,
    pub net_down: u64,
    pub last_error: String,
    pub xray_state: String,
    pub xray_error: String,
    pub guid: String,
    pub inbound_count: i64,
    pub client_count: i64,
    pub online_count: i64,
    pub active_count: i64,
    pub disabled_count: i64,
    pub depleted_count: i64,
}

/// `/panel/api/server/status` as returned by a node.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NodeStatus {
    pub cpu: f64,
    pub mem: f64,
    pub uptime: u64,
    pub net_up: u64,
    pub net_down: u64,
    pub panel_version: String,
    pub xray_version: String,
    pub xray_state: String,
    pub xray_error: String,
    pub guid: String,
    pub inbound_count: i64,
    pub client_count: i64,
    pub online_count: i64,
    pub active_count: i64,
    pub disabled_count: i64,
    pub depleted_count: i64,
}

/// An inbound option a remote node advertises for selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInboundOption {
    pub tag: String,
    pub remark: String,
    pub protocol: String,
    pub port: i64,
}

/// A hardware identifier seen for a client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientHwid {
    pub email: String,
    pub hwid: String,
    pub blocked: bool,
    pub created_at: i64,
}

/// A WireGuard peer bound to a client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireguardDevice {
    pub id: i64,
    pub email: String,
    pub public_key: String,
    pub address: String,
    pub inbound_id: i64,
    pub last_handshake: i64,
    pub created_at: i64,
}

/// An observed client source address.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientIp {
    pub email: String,
    pub ip: String,
    pub last_seen: i64,
}

/// A target watched to confirm a Reality inbound's camouflage host is alive.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealityWatcher {
    pub inbound_id: i64,
    pub target: String,
    pub enabled: bool,
    pub status: String,
    pub last_check: i64,
}

/// A subscription load balancer over outbound tags.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubBalancer {
    pub id: i64,
    pub tag: String,
    pub strategy: String,
    pub targets: Vec<String>,
}

/// A remote outbound-proxy list a tenant can subscribe to.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboundSub {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub update_interval: i64,
    pub last_fetch: i64,
    pub last_error: String,
    pub outbounds: serde_json::Value,
}

/// A share link a tenant attached to a client from outside the panel.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientExternalLink {
    pub id: i64,
    pub email: String,
    pub remark: String,
    pub url: String,
}

/// How a node comes into being.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeMode {
    /// Provisioned by an operator and always available.
    Static,
    /// Spun up on demand and released when idle.
    Dynamic,
}

impl NodeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeMode::Static => "static",
            NodeMode::Dynamic => "dynamic",
        }
    }

    pub fn parse(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("dynamic") {
            NodeMode::Dynamic
        } else {
            NodeMode::Static
        }
    }
}

/// Provisioner-side lifecycle state for one node.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeProvision {
    pub id: i64,
    pub tenant_id: i64,
    pub node_id: Option<i64>,
    pub provider: String,
    pub mode: String,
    pub template: String,
    pub region: String,
    pub instance_id: String,
    pub state: String,
    pub last_active: i64,
    pub last_scale: i64,
    pub idle_seconds: i64,
    pub max_runtime_seconds: i64,
    pub monthly_budget_cents: i64,
    pub spent_cents: i64,
    pub last_error: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// An outbound transport traffic can leave through.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboundProxy {
    pub id: i64,
    pub tenant_id: i64,
    pub name: String,
    /// `direct`, `interface`, `http`, `https`, `socks5`, `socks5h`, `wireguard`.
    pub kind: String,
    pub address: String,
    pub port: i64,
    pub username: String,
    #[serde(skip_serializing)]
    pub password: String,
    pub settings: String,
    pub enable: bool,
    pub created_at: i64,
}

/// Priority-ordered egress for traffic matching one rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingRule {
    pub id: i64,
    pub tenant_id: i64,
    pub node_id: Option<i64>,
    pub name: String,
    pub priority: i64,
    /// `all`, `inboundTag`, `domain`, `ip`, `clientEmail`.
    pub match_kind: String,
    pub match_value: String,
    pub inbound_tags: Vec<String>,
    /// Outbound proxy names, best first. Empty means `direct`.
    pub targets: Vec<String>,
    /// `failover`, `roundRobin`, `leastPing`, `random`.
    pub strategy: String,
    pub enable: bool,
    pub created_at: i64,
    pub updated_at: i64,
}
