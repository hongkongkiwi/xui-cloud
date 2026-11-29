use serde::Serialize;
use worker::*;

use crate::error::ApiError;
use crate::models::Node;

use super::types::{HeartbeatPatch, NodeEnvelope, NodeStatus, RemoteInboundOption};

/// HTTP client for one remote 3x-ui node.
///
/// This replaces 3x-ui's `runtime.Remote`: the master talks to a node over
/// plain HTTPS + `Authorization: Bearer <apiToken>` and the same
/// `{"success","msg","obj"}` envelope the node's own API returns.
pub struct NodeClient<'a> {
    node: &'a Node,
}

impl<'a> NodeClient<'a> {
    pub fn new(node: &'a Node) -> Self {
        Self { node }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.node.base_url(), path.trim_start_matches('/'))
    }

    fn headers(&self) -> Result<Headers> {
        let mut h = Headers::new();
        h.set("Content-Type", "application/json")?;
        h.set("Accept", "application/json")?;
        if !self.node.api_token.is_empty() {
            h.set("Authorization", &format!("Bearer {}", self.node.api_token))?;
        }
        Ok(h)
    }

    fn build(&self, path: &str, method: Method, body: Option<String>) -> Result<Request> {
        let mut init = RequestInit::new();
        init.with_method(method).with_headers(self.headers()?);
        if let Some(b) = body {
            init.with_body(Some(wasm_bindgen::JsValue::from_str(&b)));
        }
        Request::new_with_init(&self.url(path), &init)
    }

    async fn send<T: serde::de::DeserializeOwned>(&self, req: Request) -> Result<T, ApiError> {
        let mut resp = Fetch::Request(req)
            .send()
            .await
            .map_err(|e| ApiError::Node(e.to_string()))?;
        let status = resp.status_code();
        let env: NodeEnvelope<T> = resp
            .json()
            .await
            .map_err(|e| ApiError::Node(format!("bad response ({}): {}", status, e)))?;
        if !env.success {
            return Err(ApiError::Node(format!(
                "node {} returned {}: {}",
                self.node.name,
                status,
                env.msg
            )));
        }
        env.obj
            .ok_or_else(|| ApiError::Node(format!("node {} returned no object", self.node.name)))
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        let req = self.build(path, Method::Get, None)?;
        self.send::<T>(req).await
    }

    async fn post<B: Serialize, T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let raw = serde_json::to_string(body)?;
        let req = self.build(path, Method::Post, Some(raw))?;
        self.send::<T>(req).await
    }

    /// Probe a node's health and capture every metric a heartbeat needs.
    pub async fn status(&self) -> Result<HeartbeatPatch, ApiError> {
        let started = worker::Date::now().as_millis();
        let st: NodeStatus = self.get("panel/api/server/status").await?;
        let latency_ms = (worker::Date::now().as_millis() - started) as i64;
        Ok(HeartbeatPatch {
            status: "online".to_string(),
            latency_ms,
            xray_version: st.xray_version,
            panel_version: st.panel_version,
            cpu_pct: st.cpu,
            mem_pct: st.mem,
            uptime_secs: st.uptime,
            net_up: st.net_up,
            net_down: st.net_down,
            last_error: String::new(),
            xray_state: st.xray_state,
            xray_error: st.xray_error,
            guid: st.guid,
            inbound_count: st.inbound_count,
            client_count: st.client_count,
            online_count: st.online_count,
            active_count: st.active_count,
            disabled_count: st.disabled_count,
            depleted_count: st.depleted_count,
        })
    }

    /// Inbound options a node will accept for attachment.
    pub async fn inbound_options(&self) -> Result<Vec<RemoteInboundOption>, ApiError> {
        let v: serde_json::Value = self.get("panel/api/inbounds/list").await?;
        let arr = v.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .filter_map(|ib| {
                Some(RemoteInboundOption {
                    tag: ib.get("tag")?.as_str()?.to_string(),
                    remark: ib
                        .get("remark")
                        .and_then(|r| r.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    protocol: ib
                        .get("protocol")
                        .and_then(|r| r.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    port: ib.get("port").and_then(|r| r.as_i64()).unwrap_or(0),
                })
            })
            .collect())
    }

    pub async fn restart_xray(&self) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .post(
                "panel/api/server/restartXrayService",
                &serde_json::json!({}),
            )
            .await?;
        Ok(())
    }

    pub async fn add_inbound(&self, inbound: &serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.post("panel/api/inbounds/add", inbound).await?;
        Ok(())
    }

    pub async fn update_inbound(
        &self,
        id: &str,
        inbound: &serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .post(&format!("panel/api/inbounds/update/{id}"), inbound)
            .await?;
        Ok(())
    }

    pub async fn del_inbound(&self, id: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .post(&format!("panel/api/inbounds/del/{id}"), &serde_json::json!({}))
            .await?;
        Ok(())
    }

    pub async fn add_client(&self, payload: &serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.post("panel/api/clients/add", payload).await?;
        Ok(())
    }

    pub async fn update_client(
        &self,
        email: &str,
        payload: &serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .post(&format!("panel/api/clients/update/{email}"), payload)
            .await?;
        Ok(())
    }

    pub async fn del_client(&self, email: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .post(&format!("panel/api/clients/del/{email}"), &serde_json::json!({}))
            .await?;
        Ok(())
    }

    pub async fn online_clients(&self) -> Result<Vec<String>, ApiError> {
        let v: serde_json::Value = self
            .post("panel/api/clients/onlines", &serde_json::json!({}))
            .await?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn client_traffics(&self) -> Result<serde_json::Value, ApiError> {
        self.post(
            "panel/api/inbounds/pushClientTraffics",
            &serde_json::json!({}),
        )
        .await
    }

    pub async fn reset_client_traffic(&self, email: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .post(
                "panel/api/clients/reset",
                &serde_json::json!({ "email": email }),
            )
            .await?;
        Ok(())
    }
}

impl Node {
    /// Probe this node and persist the resulting heartbeat.
    pub async fn probe_and_store(&self, db: &D1Database) -> Result<(), ApiError> {
        let client = NodeClient::new(self);
        let patch = match client.status().await {
            Ok(p) => p,
            Err(e) => {
                mark_offline(db, self.id, &e.to_string()).await?;
                return Err(e);
            }
        };
        persist_heartbeat(db, self.id, &patch).await
    }
}

async fn mark_offline(db: &D1Database, id: i64, err: &str) -> Result<(), ApiError> {
    db.prepare(
        "UPDATE nodes SET status = 'offline', last_error = ?1, updated_at = ?2 WHERE id = ?3",
    )
    .bind(&[err.into(), crate::now_secs().into(), id.into()])?
    .run()
    .await?;
    Ok(())
}

async fn persist_heartbeat(
    db: &D1Database,
    id: i64,
    p: &HeartbeatPatch,
) -> Result<(), ApiError> {
    db.prepare(
        "UPDATE nodes SET status = ?1, last_heartbeat = ?2, latency_ms = ?3, \
         xray_version = ?4, panel_version = ?5, cpu_pct = ?6, mem_pct = ?7, \
         uptime_secs = ?8, net_up = ?9, net_down = ?10, last_error = ?11, \
         xray_state = ?12, xray_error = ?13, guid = ?14, updated_at = ?15 \
         WHERE id = ?16",
    )
    .bind(&[
        p.status.as_str().into(),
        crate::now_secs().into(),
        p.latency_ms.into(),
        p.xray_version.as_str().into(),
        p.panel_version.as_str().into(),
        p.cpu_pct.into(),
        p.mem_pct.into(),
        (p.uptime_secs as i64).into(),
        (p.net_up as i64).into(),
        (p.net_down as i64).into(),
        p.last_error.as_str().into(),
        p.xray_state.as_str().into(),
        p.xray_error.as_str().into(),
        p.guid.as_str().into(),
        crate::now_secs().into(),
        id.into(),
    ])?
    .run()
    .await?;
    Ok(())
}
