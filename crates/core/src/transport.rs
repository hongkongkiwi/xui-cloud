//! Node transport seam.
//!
//! This is the part of 3x-ui that a panel-only deployment keeps: the `Remote`
//! half of `runtime.Runtime`. On both targets it is HTTPS + JSON with
//! `Authorization: Bearer <apiToken>` against a node's `/panel/api/*`.
//!
//! Implementations: `fetch` on Cloudflare Workers, `reqwest` on the Docker
//! server. The trait is deliberately narrow — only what a control plane sends.


use crate::error::ApiError;
use crate::models::{HeartbeatPatch, Node, RemoteInboundOption};
use crate::Envelope;

// Workers run single-threaded wasm, so D1/fetch futures are not `Send`.
// Keyed on the target rather than a cargo feature: features unify across a
// workspace build and would leak the relaxation into the native server.
// Workers run single-threaded wasm where D1/fetch futures are not `Send`.
// Keyed on the target (not a cargo feature) so a workspace build cannot
// leak the relaxation into the native server.
#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]
pub trait HttpTransport: Send + Sync {
    async fn request(
        &self,
        method: &str,
        url: &str,
        bearer: Option<&str>,
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), ApiError>;

    /// Call a provisioning provider's API.
    ///
    /// Takes `X-API-Key` auth and the optional `Idempotency-Key` a provider
    /// such as InstaBox requires on lifecycle writes. Default implementation
    /// refuses, so a transport must opt in explicitly.
    async fn provider_request(
        &self,
        _method: &str,
        _url: &str,
        _api_key: &str,
        _idempotency: Option<&str>,
        _body: Option<&[u8]>,
        _timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), ApiError> {
        Err(ApiError::storage(
            "this transport cannot call provisioning providers",
        ))
    }

    /// Async sleep, so polling never blocks a runtime thread.
    ///
    /// Workers run single-threaded: a `std::thread::sleep` there freezes the
    /// whole isolate, so this must be platform-specific.
    async fn sleep_ms(&self, _ms: u64) {}

    /// Provider call that carries `X-Confirm-Delete`, which deletes require.
    async fn provider_request_confirmed(
        &self,
        _method: &str,
        _url: &str,
        _api_key: &str,
        _confirm: Option<&str>,
        _idempotency: Option<&str>,
        _timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), ApiError> {
        Err(ApiError::storage(
            "this transport cannot call provisioning providers",
        ))
    }
}


/// A client for one remote node, generic over the platform transport.
pub struct NodeClient<'a, T: HttpTransport> {
    pub node: &'a Node,
    pub transport: &'a T,
}

impl<'a, T: HttpTransport> NodeClient<'a, T> {
    pub fn new(node: &'a Node, transport: &'a T) -> Self {
        Self { node, transport }
    }

    async fn call<R: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
        timeout_ms: u64,
    ) -> Result<R, ApiError> {
        let url = format!("{}/{}", self.node.base_url(), path.trim_start_matches('/'));
        let payload = body
            .map(|b| serde_json::to_vec(&b))
            .transpose()
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
        let bearer = if self.node.api_token.is_empty() {
            None
        } else {
            Some(self.node.api_token.as_str())
        };
        let (status, raw) = self
            .transport
            .request(method, &url, bearer, payload.as_deref(), timeout_ms)
            .await?;

        let env: Envelope<R> = serde_json::from_slice(&raw).map_err(|e| {
            ApiError::Node(format!("{}: bad envelope ({}): {}", self.node.name, status, e))
        })?;
        if !env.success {
            return Err(ApiError::Node(format!(
                "{} returned {}: {}",
                self.node.name,
                status,
                env.msg
            )));
        }
        env.obj
            .ok_or_else(|| ApiError::Node(format!("{} returned no object", self.node.name)))
    }

    /// Probe `panel/api/server/status` into a heartbeat payload.
    pub async fn status(&self) -> Result<(HeartbeatPatch, i64), ApiError> {
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let st: crate::models::NodeStatus = self
            .call("GET", "panel/api/server/status", None, 10_000)
            .await?;
        let latency = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
            - started;
        Ok((
            HeartbeatPatch {
                status: "online".into(),
                latency_ms: latency,
                xray_version: st.xray_version,
                panel_version: st.panel_version,
                cpu_pct: st.cpu,
                mem_pct: st.mem,
                uptime_secs: st.uptime,
                net_up: st.net_up,
                net_down: st.net_down,
                xray_state: st.xray_state,
                xray_error: st.xray_error,
                guid: st.guid,
                inbound_count: st.inbound_count,
                client_count: st.client_count,
                online_count: st.online_count,
                active_count: st.active_count,
                disabled_count: st.disabled_count,
                depleted_count: st.depleted_count,
                ..Default::default()
            },
            latency,
        ))
    }

    pub async fn inbound_options(&self) -> Result<Vec<RemoteInboundOption>, ApiError> {
        let v: serde_json::Value = self
            .call("GET", "panel/api/inbounds/list", None, 15_000)
            .await?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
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
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn restart_xray(&self) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                "panel/api/server/restartXrayService",
                Some(serde_json::json!({})),
                15_000,
            )
            .await?;
        Ok(())
    }

    pub async fn add_inbound(&self, ib: &serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call("POST", "panel/api/inbounds/add", Some(ib.clone()), 20_000)
            .await?;
        Ok(())
    }

    pub async fn update_inbound(&self, id: &str, ib: &serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                &format!("panel/api/inbounds/update/{id}"),
                Some(ib.clone()),
                20_000,
            )
            .await?;
        Ok(())
    }

    pub async fn del_inbound(&self, id: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                &format!("panel/api/inbounds/del/{id}"),
                Some(serde_json::json!({})),
                15_000,
            )
            .await?;
        Ok(())
    }

    pub async fn add_client(&self, payload: &serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call("POST", "panel/api/clients/add", Some(payload.clone()), 20_000)
            .await?;
        Ok(())
    }

    pub async fn update_client(&self, email: &str, payload: &serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                &format!("panel/api/clients/update/{email}"),
                Some(payload.clone()),
                20_000,
            )
            .await?;
        Ok(())
    }

    /// Detach a client from one inbound on the node, leaving the record.
    pub async fn delete_client_from_inbound(
        &self,
        email: &str,
        inbound_id: i64,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                &format!("panel/api/clients/{email}/detach"),
                Some(serde_json::json!({ "inboundId": inbound_id })),
                15_000,
            )
            .await?;
        Ok(())
    }

    pub async fn del_client(&self, email: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                &format!("panel/api/clients/del/{email}"),
                Some(serde_json::json!({})),
                15_000,
            )
            .await?;
        Ok(())
    }

    pub async fn online_clients(&self) -> Result<Vec<String>, ApiError> {
        let v: serde_json::Value = self
            .call(
                "POST",
                "panel/api/clients/onlines",
                Some(serde_json::json!({})),
                15_000,
            )
            .await?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Traffic snapshot as the node reports it.
    pub async fn client_traffics(&self) -> Result<serde_json::Value, ApiError> {
        self.call(
            "POST",
            "panel/api/inbounds/pushClientTraffics",
            Some(serde_json::json!({})),
            20_000,
        )
        .await
    }

    /// Node-local actions a control plane can only proxy, never perform.
    pub async fn node_action(
        &self,
        path: &str,
        body: serde_json::Value,
        timeout_ms: u64,
    ) -> Result<serde_json::Value, ApiError> {
        self.call("POST", path, Some(body), timeout_ms).await
    }

    pub async fn node_get(&self, path: &str) -> Result<serde_json::Value, ApiError> {
        self.call("GET", path, None, 20_000).await
    }

    pub async fn restart_panel(&self) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                "panel/api/setting/restartPanel",
                Some(serde_json::json!({})),
                15_000,
            )
            .await?;
        Ok(())
    }

    pub async fn reset_client_traffic(&self, email: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .call(
                "POST",
                "panel/api/clients/reset",
                Some(serde_json::json!({ "email": email })),
                15_000,
            )
            .await?;
        Ok(())
    }
}
