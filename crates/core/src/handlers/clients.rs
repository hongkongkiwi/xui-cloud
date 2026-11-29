//! Client management: create, list, update, delete, attach/detach, traffic.
//!
//! Client creation is gated by the plan's client limit, and every push to a
//! node is scoped to the inbounds the client is attached to.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::handlers::billing::plan_for;
use crate::models::Client;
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
        ("clients/list", "GET") | ("clients", "GET") => {
            let (items, total) = ctx.store.clients(t, "", 0, 500).await?;
            Ok(json!({ "items": items, "total": total }))
        }
        (r, "GET") if r.starts_with("clients/list/paged") => {
            let search = r
                .split("search=")
                .nth(1)
                .map(|s| s.split('&').next().unwrap_or(""))
                .unwrap_or("");
            let (items, total) = ctx.store.clients(t, search, 0, 50).await?;
            Ok(json!({ "items": items, "total": total }))
        }
        (r, "GET") if r.starts_with("clients/get/") => {
            let email = decode(&r["clients/get/".len()..]);
            match ctx.store.client(t, &email).await? {
                Some(c) => serde_json::to_value(c).map_err(ApiError::from),
                None => Ok(Value::Null),
            }
        }
        ("clients/add", "POST") => {
            let email = b
                .get("email")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("email is required"))?
                .to_string();
            if ctx.store.client(t, &email).await?.is_some() {
                return Err(ApiError::Conflict(format!("client {email} already exists")));
            }

            let plan = plan_for(ctx, t).await?;
            let totals = ctx.store.tenant_totals(t).await?;
            crate::billing::can_add_client(&plan, totals.client).into_result()?;

            let mut c = client_from(&b, &email);
            crate::billing::check_client_traffic(
                &plan,
                &c,
                totals.traffic_up + totals.traffic_down,
            )
            .into_result()?;

            ctx.store.client_create(t, &c).await?;
            if let Some(inbound) = b.get("inboundId").and_then(|v| v.as_i64()) {
                ctx.store.client_attach(t, &email, inbound).await?;
                push_attach(ctx, t, &email, inbound, &mut c).await?;
            }
            Ok(json!({ "__msg": "client created" }))
        }
        (r, "POST") if r.starts_with("clients/update/") => {
            let email = decode(&r["clients/update/".len()..]);
            let existing = ctx.store.client(t, &email).await?.ok_or(ApiError::NotFound)?;
            let merged = merge(existing, &b);
            ctx.store.client_update(t, &merged).await?;
            push_all(ctx, t, &merged).await?;
            Ok(json!({ "__msg": "client updated" }))
        }
        (r, "POST") if r.starts_with("clients/del/") || r == &format!("clients/del") => {
            let email = decode(&r["clients/del/".len().min(r.len())..]);
            let existing = ctx.store.client(t, &email).await?.ok_or(ApiError::NotFound)?;
            let _ = existing;
            for inbound_id in ctx.store.client_inbound_ids(t, &email).await? {
                push_delete(ctx, t, &email, inbound_id).await?;
            }
            ctx.store.client_delete(t, &email).await?;
            Ok(json!({ "__msg": "client deleted" }))
        }
        ("clients/del", "POST") => {
            let email = b
                .get("email")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("email is required"))?
                .to_string();
            if ctx.store.client(t, &email).await?.is_none() {
                return Ok(json!({ "__msg": "client not found" }));
            }
            for inbound_id in ctx.store.client_inbound_ids(t, &email).await? {
                push_delete(ctx, t, &email, inbound_id).await?;
            }
            ctx.store.client_delete(t, &email).await?;
            Ok(json!({ "__msg": "client deleted" }))
        }
        (r, "POST") if r.ends_with("/attach") => {
            let email = decode(&r["clients/".len()..].trim_end_matches("/attach"));
            let inbound = b
                .get("inboundId")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| ApiError::bad_request("inboundId is required"))?;
            let c = ctx.store.client(t, &email).await?.ok_or(ApiError::NotFound)?;
            ctx.store.client_attach(t, &email, inbound).await?;
            push_attach(ctx, t, &email, inbound, &c).await?;
            Ok(json!({ "__msg": "client attached" }))
        }
        (r, "POST") if r.ends_with("/detach") => {
            let email = decode(&r["clients/".len()..].trim_end_matches("/detach"));
            let inbound = b
                .get("inboundId")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| ApiError::bad_request("inboundId is required"))?;
            ctx.store.client_detach(t, &email, inbound).await?;
            push_delete(ctx, t, &email, inbound).await?;
            Ok(json!({ "__msg": "client detached" }))
        }
        (r, "GET") if r.starts_with("clients/traffic/") => {
            let email = decode(&r["clients/traffic/".len()..]);
            match ctx.store.client_traffic(t, &email).await? {
                Some(tr) => serde_json::to_value(tr).map_err(ApiError::from),
                None => Ok(Value::Null),
            }
        }
        (r, "POST") if r.starts_with("clients/resetTraffic/") => {
            let email = decode(&r["clients/resetTraffic/".len()..]);
            ctx.store.client_traffic_reset(t, &email).await?;
            for inbound_id in ctx.store.client_inbound_ids(t, &email).await? {
                if let Some(ib) = ctx.store.inbound(inbound_id).await? {
                    if let Some(node_id) = ib.node_id {
                        if let Some(node) = ctx.store.node(node_id).await? {
                            let _ = crate::transport::NodeClient::new(&node, ctx.transport)
                                .reset_client_traffic(&email)
                                .await;
                        }
                    }
                }
            }
            Ok(json!({ "__msg": "traffic reset" }))
        }
        ("clients/onlines", "POST") | ("clients/onlines", "GET") => {
            let mut online = Vec::new();
            for node in ctx.store.nodes_for(t).await?.iter().filter(|n| n.enable) {
                match crate::transport::NodeClient::new(node, ctx.transport)
                    .online_clients()
                    .await
                {
                    Ok(list) => online.extend(list),
                    Err(_) => {
                        // A node that is unavailable contributes no online
                        // clients; /server/status reports it as offline.
                    }
                }
            }
            serde_json::to_value(online).map_err(ApiError::from)
        }
        _ => Err(ApiError::NotFound),
    }
}

async fn push_attach<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    _email: &str,
    inbound_id: i64,
    client: &Client,
) -> Result<(), ApiError> {
    let Some(ib) = ctx.store.inbound(inbound_id).await? else {
        return Ok(());
    };
    if ib.tenant_id != tenant_id {
        return Err(ApiError::NotFound);
    }
    let Some(node_id) = ib.node_id else {
        return Ok(());
    };
    let Some(node) = ctx.store.node(node_id).await? else {
        return Ok(());
    };
    let payload = json!({ "client": client, "inboundId": inbound_id });
    crate::transport::NodeClient::new(&node, ctx.transport)
        .add_client(&payload)
        .await
}

async fn push_all<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    client: &Client,
) -> Result<(), ApiError> {
    for inbound_id in ctx.store.client_inbound_ids(tenant_id, &client.email).await? {
        let Some(ib) = ctx.store.inbound(inbound_id).await? else { continue };
        let Some(node_id) = ib.node_id else { continue };
        let Some(node) = ctx.store.node(node_id).await? else { continue };
        let payload = json!({ "client": client, "inboundId": inbound_id });
        let _ = crate::transport::NodeClient::new(&node, ctx.transport)
            .update_client(&client.email, &payload)
            .await;
    }
    Ok(())
}

async fn push_delete<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    _email: &str,
    inbound_id: i64,
) -> Result<(), ApiError> {
    let Some(ib) = ctx.store.inbound(inbound_id).await? else { return Ok(()) };
    if ib.tenant_id != tenant_id {
        return Ok(());
    }
    let Some(node_id) = ib.node_id else { return Ok(()) };
    let Some(node) = ctx.store.node(node_id).await? else { return Ok(()) };
    let _ = crate::transport::NodeClient::new(&node, ctx.transport)
        .delete_client_from_inbound(_email, inbound_id)
        .await;
    Ok(())
}

pub(crate) fn client_from(b: &Value, email: &str) -> Client {
    let num = |k: &str| b.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    let s = |k: &str| b.get(k).and_then(|v| v.as_str()).map(str::to_string);
    Client {
        id: None,
        security: s("security").unwrap_or_default(),
        password: s("password"),
        flow: s("flow"),
        auth: s("auth"),
        email: email.to_string(),
        limit_ip: num("limitIp"),
        total_gb: num("totalGb"),
        expiry_time: num("expiryTime"),
        enable: b.get("enable").and_then(|v| v.as_bool()).unwrap_or(true),
        tg_id: num("tgId"),
        sub_id: s("subId").unwrap_or_else(|| crate::security::random_hex(10)),
        group: s("group"),
        comment: s("comment").unwrap_or_default(),
        reset: num("reset"),
        reset_day: num("resetDay"),
        reset_weekday: num("resetWeekday"),
        reset_max: num("resetMax"),
        created_at: crate::auth::now_secs(),
        updated_at: crate::auth::now_secs(),
    }
}

fn merge(mut c: Client, b: &Value) -> Client {
    if let Some(v) = b.get("enable").and_then(|v| v.as_bool()) {
        c.enable = v;
    }
    if let Some(v) = b.get("totalGb").and_then(|v| v.as_i64()) {
        c.total_gb = v;
    }
    if let Some(v) = b.get("expiryTime").and_then(|v| v.as_i64()) {
        c.expiry_time = v;
    }
    if let Some(v) = b.get("limitIp").and_then(|v| v.as_i64()) {
        c.limit_ip = v;
    }
    if let Some(v) = b.get("comment").and_then(|v| v.as_str()) {
        c.comment = v.to_string();
    }
    if let Some(v) = b.get("group").and_then(|v| v.as_str()) {
        c.group = Some(v.to_string());
    }
    c.updated_at = crate::auth::now_secs();
    c
}

/// Percent-decode a path segment from an email.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
