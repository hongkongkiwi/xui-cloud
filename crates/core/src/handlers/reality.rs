//! Reality watchers and subscription balancers.
//!
//! A watcher records whether an inbound's camouflage target still answers, so a
//! stolen-label Reality inbound can be spotted before clients notice. The probe
//! itself runs from a node; a control plane only records intent and status.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::{RealityWatcher, SubBalancer};
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::{HttpTransport, NodeClient};

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    let t = ctx.tenant_id;
    let b = body.cloned().unwrap_or(Value::Null);

    match (route, method) {
        ("reality/list", "GET") => {
            let watchers = ctx.store.reality_watchers(t).await?;
            serde_json::to_value(watchers).map_err(ApiError::from)
        }
        (r, "GET") if r.starts_with("reality/status/") => {
            let id = r["reality/status/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let w = ctx
                .store
                .reality_watchers(t)
                .await?
                .into_iter()
                .find(|w| w.inbound_id == id)
                .ok_or(ApiError::NotFound)?;
            serde_json::to_value(w).map_err(ApiError::from)
        }
        (r, "POST") if r.starts_with("reality/save/") => {
            let id = r["reality/save/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            let watcher = RealityWatcher {
                inbound_id: id,
                target: b
                    .get("target")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                enabled: b.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                status: "pending".into(),
                last_check: 0,
            };
            if watcher.target.is_empty() {
                return Err(ApiError::bad_request("target is required"));
            }
            ctx.store.reality_put(t, &watcher).await?;
            Ok(json!({ "__msg": "watcher saved" }))
        }
        (r, "POST") if r.starts_with("reality/switch/") => {
            let id = r["reality/switch/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let mut w = ctx
                .store
                .reality_watchers(t)
                .await?
                .into_iter()
                .find(|w| w.inbound_id == id)
                .ok_or(ApiError::NotFound)?;
            w.enabled = b.get("enabled").and_then(|v| v.as_bool()).unwrap_or(!w.enabled);
            ctx.store.reality_put(t, &w).await?;
            Ok(json!({ "enabled": w.enabled, "__msg": "watcher updated" }))
        }
        ("reality/test", "POST") => {
            // Probe through a node, which is the only place with network reach.
            let nodes = ctx.store.nodes_for(t).await?;
            let Some(node) = nodes.into_iter().find(|n| n.enable) else {
                return Err(ApiError::Conflict("no node available to probe from".into()));
            };
            let target = b
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("target is required"))?;
            let client = NodeClient::new(&node, ctx.transport);
            let out = client
                .node_action(
                    "panel/api/server/scanRealityTarget",
                    json!({ "target": target }),
                    30_000,
                )
                .await;
            match out {
                Ok(v) => Ok(json!({ "node": node.name, "result": v })),
                Err(e) => Ok(json!({ "node": node.name, "error": e.to_string() })),
            }
        }

        // -------------------------------------------------- sub balancers
        ("subBalancers", "GET") => {
            let list = ctx.store.sub_balancers(t).await?;
            serde_json::to_value(list).map_err(ApiError::from)
        }
        ("subBalancers", "POST") => {
            let tag = b
                .get("tag")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("tag is required"))?
                .to_string();
            let strategy = b
                .get("strategy")
                .and_then(|v| v.as_str())
                .unwrap_or("roundRobin")
                .to_string();
            let targets = b
                .get("targets")
                .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
                .unwrap_or_default();
            let id = ctx
                .store
                .sub_balancer_put(
                    t,
                    &SubBalancer {
                        id: 0,
                        tag,
                        strategy,
                        targets,
                    },
                )
                .await?;
            Ok(json!({ "id": id, "__msg": "balancer saved" }))
        }
        (r, "DELETE") if r.starts_with("subBalancers/") => {
            let id = r["subBalancers/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            if !ctx
                .store
                .sub_balancers(t)
                .await?
                .iter()
                .any(|b| b.id == id)
            {
                return Err(ApiError::NotFound);
            }
            ctx.store.sub_balancer_delete(t, id).await?;
            Ok(json!({ "__msg": "balancer deleted" }))
        }
        _ => Err(ApiError::NotFound),
    }
}
