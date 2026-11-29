//! Shared route definitions.
//!
//! Handlers are written once against `Store` + `HttpTransport` and are called
//! by both adapters (Axum router on the server, dispatcher on the Worker).
//! Keeping them here is what makes this a genuine port of one product rather
//! than two implementations.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::*;
use crate::store::{Store, UserRow};

use crate::transport::{HttpTransport, NodeClient};

/// Everything a handler may touch.
pub struct Ctx<'a, S: Store, T: HttpTransport> {
    pub store: &'a S,
    pub transport: &'a T,
    pub session_secret: &'a str,
    /// Tenant resolved once per request by the edge. Handlers must never guess.
    pub tenant_id: i64,
}

impl<'a, S: Store, T: HttpTransport> Ctx<'a, S, T> {
    pub fn new(store: &'a S, transport: &'a T, session_secret: &'a str, tenant_id: i64) -> Self {
        Self {
            store,
            transport,
            session_secret,
            tenant_id,
        }
    }
}

// ---------------------------------------------------------------- auth

pub async fn login<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    username: &str,
    password: &str,
) -> Result<Value, ApiError> {
    let user: UserRow = ctx
        .store
        .user_by_name(username)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    if !crate::auth::verify_password(password, &user.password) {
        return Err(ApiError::Unauthorized);
    }
    let token = crate::auth::issue(ctx.session_secret, user.id, user.tenant_id, &user.username);
    Ok(json!({ "username": user.username, "token": token }))
}

// ---------------------------------------------------------------- nodes

pub async fn node_probe<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    id: i64,
) -> Result<Value, ApiError> {
    let node = ctx.store.node(id).await?.ok_or(ApiError::NotFound)?;
    let client = NodeClient::new(&node, ctx.transport);
    match client.status().await {
        Ok((patch, _)) => {
            ctx.store.node_apply_heartbeat(id, &patch).await?;
            Ok(json!({ "online": true, "patch": patch }))
        }
        Err(e) => {
            ctx.store.node_mark_offline(id, &e.to_string()).await?;
            Ok(json!({ "online": false, "error": e.to_string() }))
        }
    }
}

/// Heartbeat every enabled node. Both adapters' schedulers call this.
pub async fn heartbeat_all<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
) -> Result<Vec<(String, Result<(), ApiError>)>, ApiError> {
    let nodes = ctx.store.nodes().await?;
    let mut out = Vec::new();
    for n in nodes.iter().filter(|n| n.enable) {
        let client = NodeClient::new(n, ctx.transport);
        let res = match client.status().await {
            Ok((p, _)) => ctx.store.node_apply_heartbeat(n.id, &p).await,
            Err(e) => ctx.store.node_mark_offline(n.id, &e.to_string()).await,
        };
        out.push((n.name.clone(), res));
    }
    Ok(out)
}

/// Merge a node mutation patch onto a stored node.
pub async fn node_apply_patch<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    id: i64,
    patch: &Value,
) -> Result<Node, ApiError> {
    let mut node = ctx.store.node(id).await?.ok_or(ApiError::NotFound)?;
    if let Some(v) = patch.get("name").and_then(|v| v.as_str()) {
        node.name = v.to_string();
    }
    if let Some(v) = patch.get("remark").and_then(|v| v.as_str()) {
        node.remark = v.to_string();
    }
    if let Some(v) = patch.get("scheme").and_then(|v| v.as_str()) {
        node.scheme = v.to_string();
    }
    if let Some(v) = patch.get("address").and_then(|v| v.as_str()) {
        node.address = v.to_string();
    }
    if let Some(v) = patch.get("port").and_then(|v| v.as_i64()) {
        node.port = v;
    }
    if let Some(v) = patch.get("basePath").and_then(|v| v.as_str()) {
        node.base_path = v.to_string();
    }
    if let Some(v) = patch.get("apiToken").and_then(|v| v.as_str()) {
        if !v.trim().is_empty() {
            node.api_token = v.to_string();
        }
    }
    if patch.get("clearApiToken").and_then(|v| v.as_bool()) == Some(true) {
        node.api_token.clear();
    }
    if let Some(v) = patch.get("enable").and_then(|v| v.as_bool()) {
        node.enable = v;
    }
    if let Some(v) = patch.get("tlsVerifyMode").and_then(|v| v.as_str()) {
        node.tls_verify_mode = v.to_string();
    }
    if let Some(v) = patch.get("inboundSyncMode").and_then(|v| v.as_str()) {
        node.inbound_sync_mode = v.to_string();
    }
    ctx.store.node_update(&node).await?;
    Ok(node)
}

// ---------------------------------------------------------------- inbounds

/// Push a stored inbound to its node, when it is bound to one.
pub async fn inbound_push<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    ib: &Inbound,
) -> Result<(), ApiError> {
    let Some(node_id) = ib.node_id else {
        return Ok(());
    };
    let node = ctx.store.node(node_id).await?.ok_or(ApiError::NotFound)?;
    let client = NodeClient::new(&node, ctx.transport);
    let payload = serde_json::to_value(ib).map_err(|e| ApiError::bad_request(e.to_string()))?;
    if ib.id > 0 {
        client.update_inbound(&ib.id.to_string(), &payload).await
    } else {
        client.add_inbound(&payload).await
    }
}

// ---------------------------------------------------------------- clients

/// Push a client to every node hosting one of its inbounds.
pub async fn client_push<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    client: &Client,
) -> Result<(), ApiError> {
    let inbound_ids = ctx.store.client_inbound_ids(tenant_id, &client.email).await?;
    let payload = serde_json::to_value(client).map_err(|e| ApiError::bad_request(e.to_string()))?;
    for id in inbound_ids {
        let Some(ib) = ctx.store.inbound(id).await? else {
            continue;
        };
        let Some(node_id) = ib.node_id else {
            continue;
        };
        let Some(node) = ctx.store.node(node_id).await? else {
            continue;
        };
        NodeClient::new(&node, ctx.transport)
            .add_client(&payload)
            .await?;
    }
    Ok(())
}
