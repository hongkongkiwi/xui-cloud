//! Node-local actions, proxied.
//!
//! A control plane cannot install Xray, read a node's logs, scan a Reality
//! target, or talk to WARP/PIA. Each of these forwards to the node that owns
//! the resource and returns the node's own answer, so the UI gets real data
//! rather than a fabricated success.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::{HttpTransport, NodeClient};

/// Pick the node a request should be proxied to: an explicit `nodeId`, else the
/// tenant's first enabled node.
async fn target_node<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    body: &Value,
) -> Result<crate::models::Node, ApiError> {
    let nodes = ctx.store.nodes_for(ctx.tenant_id).await?;
    let chosen = match body.get("nodeId").and_then(|v| v.as_i64()) {
        Some(id) => nodes.into_iter().find(|n| n.id == id),
        None => nodes.into_iter().find(|n| n.enable),
    };
    chosen.ok_or_else(|| {
        ApiError::Conflict("no node is reachable to perform this node-local action".into())
    })
}

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    let b = body.cloned().unwrap_or(Value::Null);

    // --- node-local reads ---
    if method == "GET" {
        let node = target_node(ctx, &b).await?;
        let client = NodeClient::new(&node, ctx.transport);
        let path = match route {
            "server/descendants" => "panel/api/server/descendants",
            "server/networkInterfaces" => "panel/api/server/networkInterfaces",
            "server/getConfigJson" => "panel/api/server/getConfigJson",
            "server/getXrayVersion" => "panel/api/server/getXrayVersion",
            "server/getPanelUpdateInfo" => "panel/api/server/getPanelUpdateInfo",
            "server/getUpdateStatus" => "panel/api/server/getUpdateStatus",
            "server/fail2banStatus" => "panel/api/server/fail2banStatus",
            "server/getDb" => "panel/api/server/getDb",
            "server/xrayMetricsState" => "panel/api/server/xrayMetricsState",
            "server/xrayObservatory" => "panel/api/server/xrayObservatory",
            "server/getXrayResult" | "getXrayResult" => "panel/api/server/getXrayResult",
            "getOutboundsTraffic" => "panel/api/server/getOutboundsTraffic",
            "server/getWebCertFiles" => "panel/api/server/getWebCertFiles",
            r if r.starts_with("server/clientIps") => "panel/api/server/clientIps",
            // Metric/history paths carry their own parameters; forward verbatim.
            r if r.starts_with("server/history/")
                || r.starts_with("server/cpuHistory/")
                || r.starts_with("server/overviewHistory/")
                || r.starts_with("server/xrayMetricsHistory/")
                || r.starts_with("server/xrayObservatoryHistory/") =>
            {
                return client.node_get(&format!("panel/api/{r}")).await;
            }
            r => {
                // Forward the route as-is; the node enforces its own scope.
                return client
                    .node_get(&format!("panel/api/{r}"))
                    .await
                    .map_err(ApiError::from);
            }
        };
        return client.node_get(path).await;
    }

    // --- node-local mutations ---
    let node = target_node(ctx, &b).await?;
    let client = NodeClient::new(&node, ctx.transport);
    let (path, timeout) = match route {
        "server/restartXrayService" => ("panel/api/server/restartXrayService", 20_000),
        "server/stopXrayService" => ("panel/api/server/stopXrayService", 20_000),
        "server/updateGeofile" => ("panel/api/server/updateGeofile", 60_000),
        "server/updateGeofile/:fileName" => ("panel/api/server/updateGeofile", 60_000),
        "server/installXray/:version" => ("panel/api/server/installXray", 120_000),
        "server/updatePanel" => ("panel/api/server/updatePanel", 60_000),
        "server/setUpdateChannel" => ("panel/api/server/setUpdateChannel", 15_000),
        "server/scanRealityTarget" => ("panel/api/server/scanRealityTarget", 30_000),
        "server/scanRealityTargets" => ("panel/api/server/scanRealityTargets", 60_000),
        r if r.starts_with("server/logs/") || r.starts_with("server/xraylogs/") => {
            // Log reads use the node's own path so tail counts are honoured.
            return client
                .node_action(&format!("panel/api/{r}"), b.clone(), 30_000)
                .await;
        }
        r if r.starts_with("server/amneziawglogs/") => {
            return client
                .node_action(&format!("panel/api/{r}"), b.clone(), 30_000)
                .await;
        }
        r if r.starts_with("server/getNew") => {
            return client
                .node_action(&format!("panel/api/{r}"), b.clone(), 15_000)
                .await;
        }
        r if r.starts_with("server/get") => {
            return client
                .node_action(&format!("panel/api/{r}"), b.clone(), 15_000)
                .await;
        }
        r if r.starts_with("setting/test") => {
            return client
                .node_action(&format!("panel/api/{r}"), b.clone(), 30_000)
                .await;
        }
        r if r.starts_with("setting/restartPanel") => {
            client.restart_panel().await?;
            return Ok(json!({ "__msg": "node panel restart requested" }));
        }
        r if r.starts_with("server/importDB") => {
            return client
                .node_action(&format!("panel/api/{r}"), b.clone(), 120_000)
                .await;
        }
        r => {
            // Anything else in this bucket is a node-local action this panel
            // cannot perform itself: forward it and let the node decide.
            return client
                .node_action(&format!("panel/api/{r}"), b.clone(), 60_000)
                .await;
        }
    };

    let mut payload = b.clone();
    if let Some(obj) = payload.as_object_mut() {
        // Strip the routing hint; nodes do not know this panel's node ids.
        obj.remove("nodeId");
    }
    client.node_action(path, payload, timeout).await
}
