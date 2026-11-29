//! Outbound proxies and routing rules API.
//!
//! Tenants define where traffic may leave (residential lines, SOCKS5 boxes, a
//! raw NIC) and then order those egresses into rules with failover.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::{OutboundProxy, RoutingRule};
use crate::routes::Ctx;
use crate::routing;
use crate::store::Store;
use crate::transport::HttpTransport;

/// Outbound formats with a defined Xray mapping.
const KINDS: &[&str] = &[
    "direct",
    "interface",
    "http",
    "https",
    "socks5",
    "socks5h",
    "wireguard",
    "blackhole",
];

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    let t = ctx.tenant_id;
    let b = body.cloned().unwrap_or(Value::Null);

    match (route, method) {
        ("outbounds", "GET") => {
            let list = ctx.store.outbound_proxies(t).await?;
            let views: Vec<_> = list
                .iter()
                .map(|p| {
                    json!({
                        "id": p.id,
                        "name": p.name,
                        "kind": p.kind,
                        "address": p.address,
                        "port": p.port,
                        "username": p.username,
                        "settings": p.settings,
                        "enable": p.enable,
                    })
                })
                .collect();
            Ok(Value::Array(views))
        }
        ("outbounds", "POST") => {
            let name = b
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("name is required"))?;
            let kind = b
                .get("kind")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("kind is required"))?;
            if !KINDS.contains(&kind) {
                return Err(ApiError::bad_request(format!(
                    "unsupported kind `{kind}`; supported: {}",
                    KINDS.join(", ")
                )));
            }
            let proxy = OutboundProxy {
                id: 0,
                tenant_id: t,
                name: name.to_string(),
                kind: kind.to_string(),
                address: b
                    .get("address")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                port: b.get("port").and_then(|v| v.as_i64()).unwrap_or(0),
                username: b
                    .get("username")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                password: b
                    .get("password")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                settings: b
                    .get("settings")
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "{}".into()),
                enable: b.get("enable").and_then(|v| v.as_bool()).unwrap_or(true),
                created_at: crate::auth::now_secs(),
            };
            // Prove it maps before storing, so a bad definition cannot sit in
            // the table and break every node's config later.
            routing::outbound_for(&proxy)?;
            let id = ctx.store.outbound_proxy_put(&proxy).await?;
            Ok(json!({ "id": id, "__msg": "outbound saved" }))
        }
        (r, "DELETE") if r.starts_with("outbounds/") => {
            let id = r["outbounds/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            if !ctx
                .store
                .outbound_proxies(t)
                .await?
                .iter()
                .any(|p| p.id == id)
            {
                return Err(ApiError::NotFound);
            }
            ctx.store.outbound_proxy_delete(t, id).await?;
            Ok(json!({ "__msg": "outbound deleted" }))
        }

        // ------------------------------------------------------ routing
        ("routing", "GET") => {
            let proxies = ctx.store.outbound_proxies(t).await?;
            let node_id = b
                .get("nodeId")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let rules = ctx.store.routing_rules_for(t, node_id).await?;
            serde_json::to_value(rules).map_err(ApiError::from)
                .and_then(|r| Ok(json!({ "rules": r, "outbounds": proxies.len() })))
        }
        ("routing", "POST") => {
            let rule = rule_from(&b, t)?;
            // Reject an unknown target at write time, not at reload time.
            let proxies = ctx.store.outbound_proxies(t).await?;
            for want in &rule.targets {
                let known = want == "direct"
                    || proxies.iter().any(|p| p.enable && &p.name == want);
                if !known {
                    return Err(ApiError::bad_request(format!(
                        "routing rule targets unknown outbound `{want}`"
                    )));
                }
            }
            if !["all", "inboundTag", "domain", "ip", "clientEmail"].contains(&rule.match_kind.as_str()) {
                return Err(ApiError::bad_request(format!(
                    "unsupported match kind `{}`",
                    rule.match_kind
                )));
            }
            let id = ctx.store.routing_rule_put(&rule).await?;
            Ok(json!({ "id": id, "__msg": "rule saved" }))
        }
        (r, "DELETE") if r.starts_with("routing/") => {
            let id = r["routing/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            if !ctx
                .store
                .routing_rules_for(t, 0)
                .await?
                .iter()
                .any(|x| x.id == id)
            {
                return Err(ApiError::NotFound);
            }
            ctx.store.routing_rule_delete(t, id).await?;
            Ok(json!({ "__msg": "rule deleted" }))
        }

        // The generated Xray config fragment for one node.
        (r, "GET") if r.starts_with("routing/preview/") => {
            let node_id = r["routing/preview/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let proxies = ctx.store.outbound_proxies(t).await?;
            let rules = ctx.store.routing_rules_for(t, node_id).await?;
            routing::build_routing(&proxies, &rules, node_id)
        }

        _ => Err(ApiError::NotFound),
    }
}

fn rule_from(b: &Value, tenant_id: i64) -> Result<RoutingRule, ApiError> {
    let name = b
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::bad_request("name is required"))?;
    let now = crate::auth::now_secs();
    Ok(RoutingRule {
        id: 0,
        tenant_id,
        node_id: b.get("nodeId").and_then(|v| v.as_i64()),
        name: name.to_string(),
        priority: b.get("priority").and_then(|v| v.as_i64()).unwrap_or(100),
        match_kind: b
            .get("matchKind")
            .and_then(|v| v.as_str())
            .unwrap_or("all")
            .to_string(),
        match_value: b
            .get("matchValue")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        inbound_tags: b
            .get("inboundTags")
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
            .unwrap_or_default(),
        targets: b
            .get("targets")
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
            .unwrap_or_default(),
        strategy: b
            .get("strategy")
            .and_then(|v| v.as_str())
            .unwrap_or("failover")
            .to_string(),
        enable: b.get("enable").and_then(|v| v.as_bool()).unwrap_or(true),
        created_at: now,
        updated_at: now,
    })
}
