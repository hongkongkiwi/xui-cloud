//! Node handlers. `node_probe`/`node_apply_patch` live in `routes.rs` and are
//! shared; these are the ones that only need the store.

use serde_json::Value;

use crate::auth::Session;
use crate::error::ApiError;
use crate::models::Node;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::{HttpTransport, NodeClient};

/// Create a node for a tenant, enforcing the plan's node limit.
pub async fn create<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    body: &Value,
) -> Result<Value, ApiError> {
    let plan = crate::handlers::billing::plan_for(ctx, tenant_id).await?;
    let totals = ctx.store.tenant_totals(tenant_id).await?;
    crate::billing::check(&plan, "nodes", plan.node_limit, totals.nodes).into_result()?;

    let api_token = body.get("apiToken").and_then(|v| v.as_str()).unwrap_or("");
    let tls_mode = body
        .get("tlsVerifyMode")
        .and_then(|v| v.as_str())
        .unwrap_or("verify");
    if api_token.is_empty() && tls_mode != "mtls" {
        return Err(ApiError::bad_request(
            "apiToken is required unless mtls is enabled",
        ));
    }

    let now = crate::auth::now_secs();
    let node = Node {
        id: 0,
        tenant_id,
        name: field(body, "name"),
        remark: field(body, "remark"),
        scheme: default(field(body, "scheme"), "https"),
        address: field(body, "address"),
        port: body.get("port").and_then(|v| v.as_i64()).unwrap_or(2053),
        base_path: default(field(body, "basePath"), "/"),
        api_token: api_token.to_string(),
        enable: body.get("enable").and_then(|v| v.as_bool()).unwrap_or(true),
        allow_private_address: body
            .get("allowPrivateAddress")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        tls_verify_mode: tls_mode.to_string(),
        pinned_cert_sha256: field(body, "pinnedCertSha256"),
        inbound_sync_mode: default(field(body, "inboundSyncMode"), "all"),
        inbound_tags: body
            .get("inboundTags")
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
            .unwrap_or_default(),
        outbound_tag: field(body, "outboundTag"),
        guid: String::new(),
        status: "unknown".into(),
        last_heartbeat: 0,
        latency_ms: 0,
        xray_version: String::new(),
        panel_version: String::new(),
        cpu_pct: 0.0,
        mem_pct: 0.0,
        uptime_secs: 0,
        net_up: 0,
        net_down: 0,
        last_error: String::new(),
        xray_state: String::new(),
        xray_error: String::new(),
        created_at: now,
        updated_at: now,
    };
    if node.name.is_empty() || node.address.is_empty() {
        return Err(ApiError::bad_request("name and address are required"));
    }
    let id = ctx.store.node_create(&node).await?;
    Ok(serde_json::json!({ "id": id }))
}

pub async fn restart_xray<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    id: i64,
) -> Result<Value, ApiError> {
    let node = tenant_node(ctx, tenant_id, id).await?;
    NodeClient::new(&node, ctx.transport).restart_xray().await?;
    Ok(Value::Null)
}

pub async fn inbound_options<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
) -> Result<Value, ApiError> {
    let mut out = Vec::new();
    for n in ctx.store.nodes_for(tenant_id).await?.iter().filter(|n| n.enable) {
        match NodeClient::new(n, ctx.transport).inbound_options().await {
            Ok(opts) => out.push(serde_json::json!({ "nodeId": n.id, "options": opts })),
            Err(e) => out.push(serde_json::json!({ "nodeId": n.id, "error": e.to_string() })),
        }
    }
    Ok(Value::Array(out))
}

/// Fetch a node and prove it belongs to the caller's tenant.
pub async fn tenant_node<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    id: i64,
) -> Result<Node, ApiError> {
    let node = ctx.store.node(id).await?.ok_or(ApiError::NotFound)?;
    if node.tenant_id != tenant_id {
        return Err(ApiError::NotFound);
    }
    Ok(node)
}

/// Build a session-scoped context helper used by adapters.
pub fn session_tenant(session: Option<&Session>) -> Option<i64> {
    session.map(|s| s.tenant_id)
}

pub fn field(body: &Value, key: &str) -> String {
    body.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

pub fn default(value: String, fallback: &str) -> String {
    if value.is_empty() {
        fallback.to_string()
    } else {
        value
    }
}
