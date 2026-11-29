use serde::{Deserialize, Serialize};

/// The only envelope shape a 3x-ui node returns.
#[derive(Debug, Deserialize)]
pub struct NodeEnvelope<T> {
    pub success: bool,
    #[serde(default)]
    pub msg: String,
    pub obj: Option<T>,
}

/// Result of probing `panel/api/server/status` on a node.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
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

/// Inbound option advertised by a remote node for selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInboundOption {
    pub tag: String,
    pub remark: String,
    pub protocol: String,
    pub port: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
