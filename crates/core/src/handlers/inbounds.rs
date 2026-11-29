//! Inbound management: create, import, list, update, delete, enable, and
//! traffic resets. Inbound settings stay opaque JSON — the panel stores and
//! forwards them, the node interprets them.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::handlers::billing::plan_for;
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
    match (route, method) {
        ("inbounds/list", "GET") | ("inbounds", "GET") => {
            let (items, total) = ctx.store.inbounds(t, None, 0, 500).await?;
            Ok(json!({ "items": items, "total": total }))
        }
        ("inbounds/get/last", "GET") => {
            let (items, _) = ctx.store.inbounds(t, None, 0, 1).await?;
            Ok(items.first().map(|i| json!(i)).unwrap_or(Value::Null))
        }
        (r, "GET") if r.starts_with("inbounds/get/") => {
            let id = parse_id(r, "inbounds/get/")?;
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            serde_json::to_value(ib).map_err(ApiError::from)
        }
        ("inbounds/add", "POST") | ("inbounds/import", "POST") => {
            let b = body.cloned().unwrap_or(Value::Null);
            let plan = plan_for(ctx, t).await?;
            let totals = ctx.store.tenant_totals(t).await?;
            crate::billing::check(&plan, "inbounds", plan.inbound_limit, totals.inbound)
                .into_result()?;

            let ib = inbound_from(&b, t)?;
            let id = ctx.store.inbound_create(&ib).await?;

            // Push to the owning node; a local failure must not silently
            // claim success, so report it alongside the stored id.
            let mut push_error = Value::Null;
            let mut stored = ib.clone();
            stored.id = id;
            if stored.node_id.is_some() {
                if let Err(e) = crate::routes::inbound_push(ctx, &stored).await {
                    push_error = Value::String(e.to_string());
                }
            }
            Ok(json!({ "id": id, "pushError": push_error, "__msg": "inbound saved" }))
        }
        (r, "POST") if r.starts_with("inbounds/update/") => {
            let id = parse_id(r, "inbounds/update/")?;
            let existing = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if existing.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            let b = body.cloned().unwrap_or(Value::Null);
            let merged = merge(existing, &b);
            ctx.store.inbound_update(&merged).await?;
            let mut push_error = Value::Null;
            if merged.node_id.is_some() {
                if let Err(e) = crate::routes::inbound_push(ctx, &merged).await {
                    push_error = Value::String(e.to_string());
                }
            }
            Ok(json!({ "id": id, "pushError": push_error, "__msg": "inbound updated" }))
        }
        (r, "POST") if r.starts_with("inbounds/del/") => {
            let id = parse_id(r, "inbounds/del/")?;
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            if let Some(node_id) = ib.node_id {
                if let Some(node) = ctx.store.node(node_id).await? {
                    let _ = crate::transport::NodeClient::new(&node, ctx.transport)
                        .del_inbound(&id.to_string())
                        .await;
                }
            }
            ctx.store.inbound_delete(id).await?;
            Ok(json!({ "__msg": "inbound deleted" }))
        }
        (r, "POST") if r.starts_with("inbounds/setEnable/") => {
            let id = parse_id(r, "inbounds/setEnable/")?;
            let enable = body
                .and_then(|b| b.get("enable"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            ctx.store.inbound_set_enable(id, enable).await?;
            Ok(json!({ "__msg": "saved" }))
        }
        (r, "POST") if r.ends_with("/resetTraffic") => {
            let id = parse_id(r, "inbounds/")?.to_string();
            let id: i64 = id.trim_end_matches("/resetTraffic").parse().map_err(|_| ApiError::NotFound)?;
            let ib = ctx.store.inbound(id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            if let Some(node_id) = ib.node_id {
                if let Some(node) = ctx.store.node(node_id).await? {
                    let _ = crate::transport::NodeClient::new(&node, ctx.transport)
                        .reset_client_traffic(&format!("inbound:{id}"))
                        .await;
                }
            }
            let mut updated = ib.clone();
            updated.up = 0;
            updated.down = 0;
            updated.last_traffic_reset_time = crate::auth::now_secs();
            ctx.store.inbound_update(&updated).await?;
            Ok(json!({ "__msg": "traffic reset" }))
        }
        ("inbounds/resetAllTraffics", "POST") => {
            let (items, _) = ctx.store.inbounds(t, None, 0, 500).await?;
            for ib in items {
                let mut u = ib.clone();
                u.up = 0;
                u.down = 0;
                u.last_traffic_reset_time = crate::auth::now_secs();
                ctx.store.inbound_update(&u).await?;
            }
            Ok(json!({ "__msg": "all traffic reset" }))
        }
        _ => Err(ApiError::NotFound),
    }
}

fn parse_id(route: &str, prefix: &str) -> Result<i64, ApiError> {
    route[prefix.len().min(route.len())..]
        .trim_end_matches('/')
        .parse()
        .map_err(|_| ApiError::bad_request("invalid id"))
}

fn num(b: &Value, k: &str, default: i64) -> i64 {
    b.get(k).and_then(|v| v.as_i64()).unwrap_or(default)
}

fn text(b: &Value, k: &str) -> Option<String> {
    b.get(k).and_then(|v| v.as_str()).map(str::to_string)
}

/// Build a new inbound from a request body.
fn inbound_from(b: &Value, tenant_id: i64) -> Result<Inbound, ApiError> {
    let protocol = text(b, "protocol").unwrap_or_default();
    let tag = text(b, "tag").unwrap_or_default();
    if protocol.is_empty() || tag.is_empty() {
        return Err(ApiError::bad_request("protocol and tag are required"));
    }
    let now = crate::auth::now_secs();
    Ok(Inbound {
        id: 0,
        tenant_id,
        user_id: 0,
        up: 0,
        down: 0,
        total: num(b, "total", 0),
        remark: text(b, "remark").unwrap_or_default(),
        enable: b.get("enable").and_then(|v| v.as_bool()).unwrap_or(true),
        expiry_time: num(b, "expiryTime", 0),
        traffic_reset: text(b, "trafficReset").unwrap_or_else(|| "never".into()),
        traffic_reset_day: num(b, "trafficResetDay", 1),
        last_traffic_reset_time: 0,
        listen: text(b, "listen").unwrap_or_default(),
        port: num(b, "port", 0),
        protocol,
        settings: json_text(b, "settings"),
        stream_settings: json_text(b, "streamSettings"),
        sniffing: json_text(b, "sniffing"),
        tag,
        node_id: b.get("nodeId").and_then(|v| v.as_i64()),
        sub_sort_index: num(b, "subSortIndex", 1),
        exclude_from_sub: b
            .get("excludeFromSub")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        origin_node_guid: text(b, "originNodeGuid").unwrap_or_default(),
        created_at: now,
        updated_at: now,
    })
}

/// A JSON field may arrive as a string or an object; store it as a string.
fn json_text(b: &Value, k: &str) -> String {
    match b.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(v) if v.is_object() || v.is_array() => v.to_string(),
        _ => "{}".to_string(),
    }
}

/// Apply a partial update without disturbing untouched fields.
fn merge(mut ib: Inbound, b: &Value) -> Inbound {
    if let Some(v) = text(b, "remark") {
        ib.remark = v;
    }
    if let Some(v) = b.get("enable").and_then(|v| v.as_bool()) {
        ib.enable = v;
    }
    if let Some(v) = b.get("port").and_then(|v| v.as_i64()) {
        ib.port = v;
    }
    if let Some(v) = text(b, "protocol") {
        ib.protocol = v;
    }
    if let Some(v) = text(b, "tag") {
        ib.tag = v;
    }
    if b.get("settings").is_some() {
        ib.settings = json_text(b, "settings");
    }
    if b.get("streamSettings").is_some() {
        ib.stream_settings = json_text(b, "streamSettings");
    }
    if b.get("expiryTime").is_some() {
        ib.expiry_time = num(b, "expiryTime", ib.expiry_time);
    }
    if b.get("nodeId").is_some() {
        ib.node_id = b.get("nodeId").and_then(|v| v.as_i64());
    }
    if let Some(v) = b.get("excludeFromSub").and_then(|v| v.as_bool()) {
        ib.exclude_from_sub = v;
    }
    ib.updated_at = crate::auth::now_secs();
    ib
}
