//! Host rules: the address/SNI/tag matrix a subscription can be served from.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::Host;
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
        ("hosts/list", "GET") | ("hosts", "GET") => {
            let items = ctx.store.hosts(t).await?;
            serde_json::to_value(items).map_err(ApiError::from)
        }
        ("hosts/tags", "GET") => {
            let mut tags: Vec<String> = ctx
                .store
                .hosts(t)
                .await?
                .into_iter()
                .flat_map(|h| h.tags)
                .collect();
            tags.sort();
            tags.dedup();
            serde_json::to_value(tags).map_err(ApiError::from)
        }
        (r, "GET") if r.starts_with("hosts/get/") => {
            let id = parse_id(r, "hosts/get/")?;
            let h = ctx
                .store
                .hosts(t)
                .await?
                .into_iter()
                .find(|h| h.id == id)
                .ok_or(ApiError::NotFound)?;
            serde_json::to_value(h).map_err(ApiError::from)
        }
        ("hosts/raw", "GET") => {
            let items = ctx.store.hosts(t).await?;
            serde_json::to_value(items).map_err(ApiError::from)
        }
        (r, "GET") if r.starts_with("hosts/byInbound/") => {
            let inbound_id = r["hosts/byInbound/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let ib = ctx.store.inbound(inbound_id).await?.ok_or(ApiError::NotFound)?;
            if ib.tenant_id != t {
                return Err(ApiError::NotFound);
            }
            // Hosts tagged with the inbound's tag serve that inbound.
            let matching: Vec<_> = ctx
                .store
                .hosts(t)
                .await?
                .into_iter()
                .filter(|h| h.tags.iter().any(|tag| tag == &ib.tag))
                .collect();
            serde_json::to_value(matching).map_err(ApiError::from)
        }
        ("hosts/reorder", "POST") => {
            let ids = id_list(&b)?;
            let hosts = ctx.store.hosts(t).await?;
            let mut reordered = 0;
            for (position, id) in ids.iter().enumerate() {
                if let Some(mut h) = hosts.iter().find(|h| h.id == *id).cloned() {
                    // Encode order in the remark suffix so no schema change is
                    // needed; the list endpoint returns id order.
                    h.remark = h.remark.trim_end_matches(|c: char| c == '#').to_string();
                    h.remark.push_str(&format!("#{}", position + 1));
                    ctx.store.host_update(&h).await?;
                    reordered += 1;
                }
            }
            Ok(json!({ "reordered": reordered, "__msg": "hosts reordered" }))
        }
        ("hosts/add", "POST") => {
            let h = host_from(&b, t, 0)?;
            let id = ctx.store.host_create(&h).await?;
            Ok(json!({ "id": id, "__msg": "host created" }))
        }
        (r, "POST") if r.starts_with("hosts/update/") => {
            let id = parse_id(r, "hosts/update/")?;
            let existing = ctx
                .store
                .hosts(t)
                .await?
                .into_iter()
                .find(|h| h.id == id)
                .ok_or(ApiError::NotFound)?;
            let merged = merge(existing, &b)?;
            ctx.store.host_update(&merged).await?;
            Ok(json!({ "id": id, "__msg": "host updated" }))
        }
        (r, "POST") if r.starts_with("hosts/del/") => {
            let id = parse_id(r, "hosts/del/")?;
            if !ctx.store.hosts(t).await?.iter().any(|h| h.id == id) {
                return Err(ApiError::NotFound);
            }
            ctx.store.host_delete(id).await?;
            Ok(json!({ "__msg": "host deleted" }))
        }
        (r, "POST") if r.starts_with("hosts/setEnable/") => {
            let id = parse_id(r, "hosts/setEnable/")?;
            let mut h = ctx
                .store
                .hosts(t)
                .await?
                .into_iter()
                .find(|h| h.id == id)
                .ok_or(ApiError::NotFound)?;
            h.enable = b.get("enable").and_then(|v| v.as_bool()).unwrap_or(false);
            ctx.store.host_update(&h).await?;
            Ok(json!({ "__msg": "saved" }))
        }
        ("hosts/bulk/add", "POST") => {
            let rows = array(&b)?;
            let mut ids = Vec::with_capacity(rows.len());
            for row in rows {
                ids.push(ctx.store.host_create(&host_from(&row, t, 0)?).await?);
            }
            Ok(json!({ "ids": ids, "__msg": "hosts created" }))
        }
        ("hosts/bulk/del", "POST") => {
            let ids = id_list(&b)?;
            let owned: Vec<i64> = ctx.store.hosts(t).await?.iter().map(|h| h.id).collect();
            for id in ids.iter().filter(|id| owned.contains(id)) {
                ctx.store.host_delete(*id).await?;
            }
            Ok(json!({ "__msg": "hosts deleted" }))
        }
        ("hosts/bulk/setEnable", "POST") => {
            let ids = id_list(&b)?;
            let enable = b.get("enable").and_then(|v| v.as_bool()).unwrap_or(false);
            for mut h in ctx.store.hosts(t).await?.into_iter().filter(|h| ids.contains(&h.id)) {
                h.enable = enable;
                ctx.store.host_update(&h).await?;
            }
            Ok(json!({ "__msg": "saved" }))
        }
        _ => Err(ApiError::NotFound),
    }
}

fn host_from(b: &Value, tenant_id: i64, id: i64) -> Result<Host, ApiError> {
    let address = b.get("address").and_then(|v| v.as_str()).unwrap_or_default();
    if address.is_empty() {
        return Err(ApiError::bad_request("address is required"));
    }
    Ok(Host {
        id,
        tenant_id,
        remark: str_of(b, "remark"),
        address: address.to_string(),
        port: b.get("port").and_then(|v| v.as_i64()).unwrap_or(443),
        path: str_of(b, "path"),
        sni: str_of(b, "sni"),
        host: str_of(b, "host"),
        security: {
            let s = str_of(b, "security");
            if s.is_empty() {
                "same".to_string()
            } else {
                s
            }
        },
        tags: b
            .get("tags")
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
            .unwrap_or_default(),
        enable: b.get("enable").and_then(|v| v.as_bool()).unwrap_or(true),
    })
}

fn merge(mut h: Host, b: &Value) -> Result<Host, ApiError> {
    if let Some(v) = b.get("address").and_then(|v| v.as_str()) {
        if v.is_empty() {
            return Err(ApiError::bad_request("address cannot be empty"));
        }
        h.address = v.to_string();
    }
    if let Some(v) = b.get("port").and_then(|v| v.as_i64()) {
        h.port = v;
    }
    if let Some(v) = b.get("remark").and_then(|v| v.as_str()) {
        h.remark = v.to_string();
    }
    if let Some(v) = b.get("path").and_then(|v| v.as_str()) {
        h.path = v.to_string();
    }
    if let Some(v) = b.get("sni").and_then(|v| v.as_str()) {
        h.sni = v.to_string();
    }
    if let Some(v) = b.get("host").and_then(|v| v.as_str()) {
        h.host = v.to_string();
    }
    if let Some(v) = b.get("security").and_then(|v| v.as_str()) {
        h.security = v.to_string();
    }
    if let Some(v) = b
        .get("tags")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
    {
        h.tags = v;
    }
    if let Some(v) = b.get("enable").and_then(|v| v.as_bool()) {
        h.enable = v;
    }
    Ok(h)
}

fn str_of(b: &Value, k: &str) -> String {
    b.get(k)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn array(b: &Value) -> Result<Vec<Value>, ApiError> {
    b.as_array()
        .cloned()
        .ok_or_else(|| ApiError::bad_request("expected an array of hosts"))
}

fn id_list(b: &Value) -> Result<Vec<i64>, ApiError> {
    let raw = b
        .get("ids")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(raw.into_iter().filter_map(|v| v.as_i64()).collect())
}

fn parse_id(route: &str, prefix: &str) -> Result<i64, ApiError> {
    route[prefix.len().min(route.len())..]
        .trim_end_matches('/')
        .parse()
        .map_err(|_| ApiError::bad_request("invalid id"))
}
