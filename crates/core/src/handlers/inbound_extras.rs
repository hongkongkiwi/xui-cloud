//! Inbound extras: slimming, fallbacks, sort index, bulk delete, client
//! detach-all, traffic push, and the derived share-link list.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::Inbound;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    let t = ctx.tenant_id;
    let b = body.cloned().unwrap_or(Value::Null);

    match (route, method) {
        ("inbounds/list/slim", "GET") => {
            let (items, total) = ctx.store.inbounds(t, None, 0, 500).await?;
            let slim: Vec<_> = items
                .iter()
                .map(|i| {
                    json!({
                        "id": i.id,
                        "tag": i.tag,
                        "remark": i.remark,
                        "protocol": i.protocol,
                        "port": i.port,
                        "enable": i.enable,
                        "nodeId": i.node_id,
                    })
                })
                .collect();
            Ok(json!({ "items": slim, "total": total }))
        }
        ("inbounds/options", "GET") => {
            let (items, _) = ctx.store.inbounds(t, None, 0, 500).await?;
            let opts: Vec<_> = items
                .iter()
                .map(|i| json!({ "id": i.id, "tag": i.tag, "remark": i.remark }))
                .collect();
            serde_json::to_value(opts).map_err(ApiError::from)
        }
        ("inbounds/allLinks", "GET") => {
            let (items, _) = ctx.store.inbounds(t, None, 0, 500).await?;
            let (clients, _) = ctx.store.clients(t, "", 0, 500).await?;
            let mut out = Vec::new();
            for ib in items.iter().filter(|i| i.enable && !i.exclude_from_sub) {
                for c in clients.iter().filter(|c| c.enable) {
                    if let Some(link) =
                        crate::handlers::sub::link_for_inbound(ctx, ib, c).await?
                    {
                        out.push(json!({ "inboundId": ib.id, "email": c.email, "link": link }));
                    }
                }
            }
            serde_json::to_value(out).map_err(ApiError::from)
        }
        ("inbounds/amneziawgKernelReadiness", "GET") => {
            // This panel hosts no kernel interfaces; say so instead of guessing.
            Ok(json!({ "ready": false, "reason": "control plane hosts no local core" }))
        }
        (r, "GET") if r.starts_with("inbounds/get/") && !r.ends_with("/fallbacks") => {
            let id = parse_id(r, "inbounds/get/")?;
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            serde_json::to_value(ib).map_err(ApiError::from)
        }
        (r, "GET") if r.starts_with("inbounds/") && r.ends_with("/fallbacks") => {
            let id = parse_id(r, "inbounds/")?.to_string();
            let id: i64 = id
                .trim_end_matches("/fallbacks")
                .parse()
                .map_err(|_| ApiError::NotFound)?;
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            let fallbacks = ib
                .settings
                .parse::<Value>()
                .ok()
                .and_then(|v| v.get("fallbacks").cloned())
                .unwrap_or_else(|| json!([]));
            Ok(fallbacks)
        }
        (r, "POST") if r.starts_with("inbounds/") && r.ends_with("/fallbacks") => {
            let id_msg = parse_id(r, "inbounds/")?.to_string();
            let id: i64 = id_msg
                .trim_end_matches("/fallbacks")
                .parse()
                .map_err(|_| ApiError::NotFound)?;
            let mut ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            let mut settings: Value =
                serde_json::from_str(&ib.settings).unwrap_or_else(|_| json!({}));
            let list = b.get("fallbacks").cloned().unwrap_or_else(|| json!([]));
            if let Some(obj) = settings.as_object_mut() {
                obj.insert("fallbacks".into(), list);
            }
            ib.settings = settings.to_string();
            ib.updated_at = crate::auth::now_secs();
            ctx.store.inbound_update(&ib).await?;
            let _ = crate::routes::inbound_push(ctx, &ib).await;
            Ok(json!({ "__msg": "fallbacks saved" }))
        }
        (r, "POST") if r.ends_with("/resetTraffic") && r.starts_with("inbounds/") => {
            let id: i64 = r
                .trim_start_matches("inbounds/")
                .trim_end_matches("/resetTraffic")
                .trim_end_matches('/')
                .parse()
                .map_err(|_| ApiError::NotFound)?;
            let mut ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            ib.up = 0;
            ib.down = 0;
            ib.last_traffic_reset_time = crate::auth::now_secs();
            ctx.store.inbound_update(&ib).await?;
            Ok(json!({ "__msg": "traffic reset" }))
        }
        ("inbounds/resetAllTraffics", "POST") => {
            let (items, _) = ctx.store.inbounds(t, None, 0, 500).await?;
            for mut ib in items {
                ib.up = 0;
                ib.down = 0;
                ib.last_traffic_reset_time = crate::auth::now_secs();
                ctx.store.inbound_update(&ib).await?;
            }
            Ok(json!({ "__msg": "all traffic reset" }))
        }
        (r, "POST") if r.ends_with("/subSortIndex") => {
            let id: i64 = r
                .trim_start_matches("inbounds/")
                .trim_end_matches("/subSortIndex")
                .trim_end_matches('/')
                .parse()
                .map_err(|_| ApiError::NotFound)?;
            let mut ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            ib.sub_sort_index = b
                .get("subSortIndex")
                .and_then(|v| v.as_i64())
                .unwrap_or(ib.sub_sort_index);
            ib.updated_at = crate::auth::now_secs();
            ctx.store.inbound_update(&ib).await?;
            Ok(json!({ "__msg": "saved" }))
        }
        (r, "POST") if r.ends_with("/delAllClients") => {
            let id: i64 = r
                .trim_start_matches("inbounds/")
                .trim_end_matches("/delAllClients")
                .trim_end_matches('/')
                .parse()
                .map_err(|_| ApiError::NotFound)?;
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            let (clients, _) = ctx.store.clients(t, "", 0, 500).await?;
            let mut detached = 0;
            for c in clients {
                let ids = ctx.store.client_inbound_ids(t, &c.email).await?;
                if ids.contains(&id) {
                    ctx.store.client_detach(t, &c.email, id).await?;
                    detached += 1;
                }
            }
            Ok(json!({ "detached": detached, "__msg": "clients detached" }))
        }
        ("inbounds/bulkDel", "POST") => {
            let ids: Vec<i64> = b
                .get("ids")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|v| v.as_i64())
                .collect();
            let owned: Vec<i64> = ctx
                .store
                .inbounds(t, None, 0, 500)
                .await?
                .0
                .iter()
                .map(|i| i.id)
                .collect();
            let mut deleted = 0;
            for id in ids.iter().filter(|id| owned.contains(id)) {
                if let Some(ib) = ctx.store.inbound(*id).await? {
                    if let Some(node_id) = ib.node_id {
                        if let Some(node) = ctx.store.node(node_id).await? {
                            let _ = crate::transport::NodeClient::new(&node, ctx.transport)
                                .del_inbound(&id.to_string())
                                .await;
                        }
                    }
                }
                ctx.store.inbound_delete(*id).await?;
                deleted += 1;
            }
            Ok(json!({ "deleted": deleted, "__msg": "inbounds deleted" }))
        }
        ("inbounds/pushClientTraffics", "POST") => {
            // Pull traffic from every node and persist what it reports.
            let mut pushed = 0;
            for node in ctx.store.nodes_for(t).await?.iter().filter(|n| n.enable) {
                let client = crate::transport::NodeClient::new(node, ctx.transport);
                if let Ok(v) = client.client_traffics().await {
                    let rows = v.as_array().cloned().unwrap_or_default();
                    for row in rows {
                        let email = row
                            .get("email")
                            .and_then(|e| e.as_str())
                            .unwrap_or_default()
                            .to_string();
                        if email.is_empty() {
                            continue;
                        }
                        if let Some(mut tr) = ctx.store.client_traffic(t, &email).await? {
                            tr.up = row.get("up").and_then(|x| x.as_i64()).unwrap_or(tr.up);
                            tr.down = row.get("down").and_then(|x| x.as_i64()).unwrap_or(tr.down);
                            ctx.store.client_traffic_put(&tr).await?;
                            pushed += 1;
                        }
                    }
                }
            }
            Ok(json!({ "updated": pushed, "__msg": "traffic pushed" }))
        }
        _ => Err(ApiError::NotFound),
    }
}

fn parse_id(route: &str, prefix: &str) -> Result<i64, ApiError> {
    route[prefix.len().min(route.len())..]
        .trim_end_matches('/')
        .trim_end_matches("/fallbacks")
        .parse()
        .map_err(|_| ApiError::bad_request("invalid id"))
}

/// Helper for `inbounds/allLinks` callers that need the raw parsed inbound.
pub fn settings_of(ib: &Inbound) -> Value {
    serde_json::from_str(&ib.settings).unwrap_or(Value::Null)
}
