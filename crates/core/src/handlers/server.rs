//! Panel-level server endpoints. Node-local core control is proxied, never faked.

use serde_json::Value;

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::{HttpTransport, NodeClient};

/// Aggregate status: this panel plus every node it manages.
pub async fn status<S: Store, T: HttpTransport>(ctx: &Ctx<'_, S, T>) -> Result<Value, ApiError> {
    let nodes = ctx.store.nodes().await?;
    let totals = ctx.store.totals().await?;
    let mut online = 0;

    let mut detail = Vec::with_capacity(nodes.len());
    for n in &nodes {
        let reachable = match NodeClient::new(n, ctx.transport).status().await {
            Ok((p, _)) => {
                online += 1;
                Some(p)
            }
            Err(e) => {
                let _ = ctx.store.node_mark_offline(n.id, &e.to_string()).await;
                None
            }
        };
        detail.push(serde_json::json!({
            "id": n.id,
            "name": n.name,
            "status": if reachable.is_some() { "online" } else { "offline" },
            "xrayState": n.xray_state,
            "xrayError": n.xray_error,
        }));
    }

    Ok(serde_json::json!({
        "panel": {
            "name": "xui-cloud",
            "nodesTotal": nodes.len(),
            "nodesOnline": online,
            // A Workers deployment never hosts a core; this is the truth.
            "hostsLocalXray": false,
        },
        "totals": totals,
        "nodes": detail,
    }))
}
