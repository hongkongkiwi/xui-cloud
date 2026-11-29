use serde::{Deserialize, Serialize};
use worker::*;

use crate::error::ApiError;

/// Mirrors `model.Node` in 3x-ui. `api_token` is write-only on the wire.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: i64,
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
    /// Public view: replaces the credential with a presence flag.
    pub fn view(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.insert(
                "hasApiToken".to_string(),
                serde_json::Value::Bool(!self.api_token.is_empty()),
            );
        }
        v
    }

    pub fn base_url(&self) -> String {
        let path = self.base_path.trim_end_matches('/');
        format!("{}://{}:{}{}", self.scheme, self.address, self.port, path)
    }

    pub fn from_row(row: &D1Result) -> Vec<Self> {
        row.results::<serde_json::Value>()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|v| serde_json::from_value::<NodeRow>(v).ok())
            .map(|r| r.into_node())
            .collect()
    }

    pub async fn list(db: &D1Database) -> Result<Vec<Self>, ApiError> {
        let res = db.prepare("SELECT * FROM nodes ORDER BY name ASC").all().await?;
        let rows = res.results::<NodeRow>()?;
        Ok(rows.into_iter().map(|r| r.into_node()).collect())
    }

    pub async fn get(db: &D1Database, id: i64) -> Result<Option<Self>, ApiError> {
        let res = db
            .prepare("SELECT * FROM nodes WHERE id = ?1")
            .bind(&[id.into()])?
            .all()
            .await?;
        let rows = res.results::<NodeRow>()?;
        Ok(rows.into_iter().next().map(|r| r.into_node()))
    }
}

/// D1 returns snake_case columns with integer booleans.
#[derive(Debug, Deserialize)]
struct NodeRow {
    id: i64,
    name: String,
    remark: String,
    scheme: String,
    address: String,
    port: i64,
    base_path: String,
    api_token: String,
    enable: i64,
    allow_private_address: i64,
    tls_verify_mode: String,
    pinned_cert_sha256: String,
    inbound_sync_mode: String,
    inbound_tags: String,
    outbound_tag: String,
    guid: String,
    status: String,
    last_heartbeat: i64,
    latency_ms: i64,
    xray_version: String,
    panel_version: String,
    cpu_pct: f64,
    mem_pct: f64,
    uptime_secs: i64,
    net_up: i64,
    net_down: i64,
    last_error: String,
    xray_state: String,
    xray_error: String,
    created_at: i64,
    updated_at: i64,
}

impl NodeRow {
    fn into_node(self) -> Node {
        Node {
            id: self.id,
            name: self.name,
            remark: self.remark,
            scheme: self.scheme,
            address: self.address,
            port: self.port,
            base_path: self.base_path,
            api_token: self.api_token,
            enable: self.enable != 0,
            allow_private_address: self.allow_private_address != 0,
            tls_verify_mode: self.tls_verify_mode,
            pinned_cert_sha256: self.pinned_cert_sha256,
            inbound_sync_mode: self.inbound_sync_mode,
            inbound_tags: serde_json::from_str(&self.inbound_tags).unwrap_or_default(),
            outbound_tag: self.outbound_tag,
            guid: self.guid,
            status: self.status,
            last_heartbeat: self.last_heartbeat,
            latency_ms: self.latency_ms,
            xray_version: self.xray_version,
            panel_version: self.panel_version,
            cpu_pct: self.cpu_pct,
            mem_pct: self.mem_pct,
            uptime_secs: self.uptime_secs,
            net_up: self.net_up,
            net_down: self.net_down,
            last_error: self.last_error,
            xray_state: self.xray_state,
            xray_error: self.xray_error,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// Inbound as stored locally, mirroring `model.Inbound` for panel-only use.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inbound {
    pub id: i64,
    pub remark: String,
    pub enable: bool,
    pub port: i64,
    pub protocol: String,
    pub settings: String,
    pub stream_settings: String,
    pub sniffing: String,
    pub tag: String,
    pub node_id: Option<i64>,
    pub up: i64,
    pub down: i64,
    pub total: i64,
    pub expiry_time: i64,
    pub traffic_reset: String,
    pub traffic_reset_day: i64,
    pub last_traffic_reset_time: i64,
    pub sub_sort_index: i64,
    pub exclude_from_sub: bool,
    pub origin_node_guid: String,
}

/// Client traffic record, mirroring `xray.ClientTraffic`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientTraffic {
    pub id: i64,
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

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiToken {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    pub created_at: i64,
}
