//! Minimal request/response types shared by both adapters.
//!
//! Axum and Workers both translate their native types into these, call
//! `dispatch`, and translate the result back. That is what keeps the two
//! deployment targets behaviorally identical.

use serde_json::Value;

use crate::error::ApiError;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::HttpTransport;

#[derive(Debug, Clone)]
pub struct ApiRequest {
    pub method: String,
    /// Path relative to the panel prefix, e.g. `nodes/list`.
    pub route: String,
    pub body: Option<Value>,
    /// Verified caller, if any.
    pub session: Option<crate::auth::Session>,
    /// Tenant resolved from a session or API key.
    pub tenant_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct ApiResponse {
    pub status: u16,
    pub body: Value,
}

impl ApiResponse {
    pub fn ok(obj: Value) -> Self {
        Self {
            status: 200,
            body: serde_json::json!({ "success": true, "msg": "", "obj": obj }),
        }
    }

    pub fn msg(msg: impl Into<String>, obj: Value) -> Self {
        let msg: String = msg.into();
        Self {
            status: 200,
            body: serde_json::json!({ "success": true, "msg": msg, "obj": obj }),
        }
    }

    pub fn fail(status: u16, msg: impl Into<String>) -> Self {
        let msg: String = msg.into();
        Self {
            status,
            body: serde_json::json!({ "success": false, "msg": msg }),
        }
    }
}

impl From<ApiError> for ApiResponse {
    fn from(e: ApiError) -> Self {
        let status = match e {
            ApiError::Unauthorized => 401,
            ApiError::NotFound => 404,
            ApiError::Conflict(_) => 409,
            ApiError::BadRequest(_) => 400,
            ApiError::Storage(_) | ApiError::Node(_) => 502,
        };
        ApiResponse::fail(status, e.to_string())
    }
}

/// Route one API call to its handler. Auth is required for everything except
/// login/logout/session.
pub async fn dispatch<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    req: ApiRequest,
) -> ApiResponse {
    let open = matches!(
        req.route.as_str(),
        "login" | "logout" | "session" | "csrf-token"
    );

    if !open && req.tenant_id.is_none() {
        return ApiResponse::from(ApiError::Unauthorized);
    }
    let tenant_id = req.tenant_id.unwrap_or(0);
    let scoped = crate::routes::Ctx::new(ctx.store, ctx.transport, ctx.session_secret, tenant_id);

    let result = route(&scoped, req, tenant_id).await;
    match result {
        Ok(v) => {
            if let Some(msg) = v.get("__msg").and_then(|m| m.as_str()) {
                let mut obj = v.clone();
                if let Some(o) = obj.as_object_mut() {
                    o.remove("__msg");
                }
                ApiResponse::msg(msg, obj)
            } else {
                ApiResponse::ok(v)
            }
        }
        Err(e) => ApiResponse::from(e),
    }
}

async fn route<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    req: ApiRequest,
    tenant_id: i64,
) -> Result<Value, ApiError> {
    let r = req.route.as_str();
    let body = req.body.clone().unwrap_or(Value::Null);
    let method = req.method.to_uppercase();

    match (r, method.as_str()) {
        ("login", "POST") => {
            let username = body.get("username").and_then(|v| v.as_str()).unwrap_or("");
            let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
            crate::routes::login(ctx, username, password).await
        }
        ("session", "GET") => match &req.session {
            Some(s) => Ok(serde_json::json!({ "username": s.username, "exp": s.exp })),
            None => Err(ApiError::Unauthorized),
        },
        ("logout", "POST") => Ok(Value::Null),
        // Double-submit CSRF token: random per request, bound to the session
        // cookie by the adapter. Stateless by design on a control plane.
        ("csrf-token", "GET") => Ok(serde_json::json!({ "token": crate::security::random_hex(16) })),

        // nodes
        ("nodes/list", "GET") | ("nodes", "GET") => {
            let nodes = ctx.store.nodes_for(tenant_id).await?;
            Ok(Value::Array(nodes.iter().map(|n| n.view()).collect()))
        }
        (r, "GET") if r.starts_with("nodes/get/") => {
            let id = id_from(r, "nodes/get/")?;
            let n = ctx.store.node(id).await?.ok_or(ApiError::NotFound)?;
            if n.tenant_id != tenant_id {
                return Err(ApiError::NotFound);
            }
            Ok(n.view())
        }
        ("nodes/add", "POST") => crate::handlers::nodes::create(ctx, tenant_id, &body).await,
        (r, "POST") if r.starts_with("nodes/update/") => {
            let id = id_from(r, "nodes/update/")?;
            let n = crate::routes::node_apply_patch(ctx, id, &body).await?;
            Ok(n.view())
        }
        (r, "POST") if r.starts_with("nodes/del/") => {
            let id = id_from(r, "nodes/del/")?;
            ctx.store.node_delete(id).await?;
            Ok(Value::Null)
        }
        (r, "POST") if r.starts_with("nodes/setEnable/") => {
            let id = id_from(r, "nodes/setEnable/")?;
            let enable = body.get("enable").and_then(|v| v.as_bool()).unwrap_or(false);
            ctx.store.node_set_enable(id, enable).await?;
            Ok(Value::Null)
        }
        ("nodes/test", "POST") => {
            let id = body.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            crate::routes::node_probe(ctx, id).await
        }
        (r, "POST") if r.starts_with("nodes/probe/") => {
            let id = id_from(r, "nodes/probe/")?;
            crate::routes::node_probe(ctx, id).await
        }
        (r, "POST") if r.starts_with("nodes/restartXray/") => {
            let id = id_from(r, "nodes/restartXray/")?;
            crate::handlers::nodes::restart_xray(ctx, tenant_id, id).await
        }
        (r, "POST") if r.starts_with("nodes/inbounds") => {
            crate::handlers::nodes::inbound_options(ctx, tenant_id).await
        }

        // server
        ("server/status", "GET") => crate::handlers::server::status(ctx).await,
        ("server/totals", "GET") => {
            let t = ctx.store.tenant_totals(tenant_id).await?;
            serde_json::to_value(t).map_err(ApiError::from)
        }

        // tenancy & billing
        (r, m) if r.starts_with("tenants") => {
            crate::handlers::tenants::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("plans") => {
            crate::handlers::plans::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("subscriptions") => {
            crate::handlers::subscriptions::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("invoices") => {
            crate::handlers::invoices::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("usage") => {
            crate::handlers::usage::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("apikeys") => {
            crate::handlers::apikeys::handle(ctx, r, m, Some(&body)).await
        }

        // descriptors and generators (must precede the generic prefixes)
        // Descriptors, generators and panel-local metadata. Meta owns a known
        // set; anything it declines falls through to the node proxy below.
        (r, m)
            if r == "openapi.json"
                || r == "api-docs"
                || r == "sponsors"
                || r.starts_with("sponsors/logo/")
                || r == "getDefaultJsonConfig"
                || r.starts_with("setting/getDefaultJsonConfig")
                || r == "getMigration"
                || r.starts_with("server/getMigration")
                || r == "getNewUUID"
                || r.starts_with("server/getNewUUID")
                || r == "getNewVlessEnc"
                || r.starts_with("server/getNewVlessEnc")
                || r == "getNewX25519Cert"
                || r.starts_with("server/getNewX25519Cert")
                || r.starts_with("server/getNewmldsa65")
                || r == "getNewmldsa65"
                || r.starts_with("server/getNewmlkem768")
                || r == "getNewmlkem768"
                || r == "getTwoFactorEnable"
                || r == "defaultSettings"
                || r.starts_with("setting/defaultSettings")
                || r == "validateRegex"
                || r.starts_with("setting/validateRegex")
                || r == "tgBotCapabilities"
                || r.starts_with("setting/tgBotCapabilities")
                || r == "attachCandidates"
                || r.starts_with("clients/attachCandidates")
                || r.starts_with("happLink/")
                || r.starts_with("clients/happLink/")
                || r.starts_with("clients/updateTraffic/")
                || r.starts_with("outbound-subs")
                || r.starts_with("xray/outbound-subs")
                || r == "balancerStatus"
                || r == "balancerOverride"
                || r.starts_with("xray/balancerStatus")
                || r.starts_with("xray/balancerOverride") =>
        {
            crate::handlers::meta::handle(ctx, r, m, Some(&body)).await
        }

        // node-local actions a control plane can only proxy
        (r, m) if r.starts_with("server/logs/")
            || r.starts_with("server/xraylogs/")
            || r.starts_with("server/amneziawglogs/")
            || r == "server/networkInterfaces"
            || r == "server/descendants"
            || r == "server/getConfigJson"
            || r == "server/getXrayVersion"
            || r == "server/getPanelUpdateInfo"
            || r == "server/getUpdateStatus"
            || r == "server/fail2banStatus"
            || r == "server/getDb"
            || r == "server/xrayMetricsState"
            || r == "server/xrayObservatory"
            || r == "server/restartXrayService"
            || r == "server/stopXrayService"
            || r.starts_with("server/updateGeofile")
            || r.starts_with("server/installXray")
            || r == "server/updatePanel"
            || r == "server/setUpdateChannel"
            || r == "nodes/certFingerprint"
            || r.starts_with("nodes/webCert/")
            || r.starts_with("nodes/history/")
            || r.starts_with("geodata/")
            || r.starts_with("server/geodata/")
            || r.starts_with("xray/geodata/")
            || r.starts_with("xray/")
            || r.starts_with("server/history/")
            || r.starts_with("server/cpuHistory/")
            || r.starts_with("server/overviewHistory/")
            || r.starts_with("server/xrayMetricsHistory/")
            || r.starts_with("server/xrayObservatoryHistory/")
            || r == "getOutboundsTraffic"
            || r == "resetOutboundsTraffic"
            || r == "getXrayResult"
            || r == "server/getXrayResult"
            || r == "routeTest"
            || r == "testOutbound"
            || r == "testOutbounds"
            || r == "testDiscord"
            || r == "testWechat"
            || r == "backuptotgbot"
            || r.starts_with("warp/")
            || r.starts_with("pia/")
            || r.starts_with("nord/")
            || r.starts_with("getNewEchCert")
            || r.starts_with("xrayObservatoryHistory/")
            || r.starts_with("server/scanRealityTarget")
            || r.starts_with("server/getNew")
            || r.starts_with("server/getWebCertFiles")
            || r.starts_with("server/getCertHash")
            || r.starts_with("server/getRemoteCertHash")
            || r.starts_with("server/clientIps")
            || r.starts_with("setting/test")
            || r == "setting/restartPanel"
            || r.starts_with("server/importDB") =>
        {
            crate::handlers::node_proxy::handle(ctx, r, m, Some(&body)).await
        }

        // provisioning and dynamic nodes
        (r, m) if r.starts_with("provisions") || r == "providers" => {
            crate::handlers::provisions::handle(ctx, r, m, Some(&body)).await
        }

        // outbound egress and routing rules
        (r, m) if r.starts_with("outbounds") || r.starts_with("routing") => {
            crate::handlers::routing::handle(ctx, r, m, Some(&body)).await
        }

        // reality watchers and sub balancers
        (r, m) if r.starts_with("reality/") || r == "reality/test" || r.starts_with("subBalancers") => {
            crate::handlers::reality::handle(ctx, r, m, Some(&body)).await
        }

        // collections, most specific first
        (r, m) if r.starts_with("inbounds") => {
            match crate::handlers::inbound_extras::handle(ctx, r, m, Some(&body)).await {
                Err(ApiError::NotFound) => {
                    crate::handlers::inbounds::handle(ctx, r, m, Some(&body)).await
                }
                other => other,
            }
        }
        (r, m) if r.starts_with("clients") => {
            match crate::handlers::client_extras::handle(ctx, r, m, Some(&body)).await {
                Err(ApiError::NotFound) => {
                    crate::handlers::clients::handle(ctx, r, m, Some(&body)).await
                }
                other => other,
            }
        }
        (r, m) if r.starts_with("hosts") => {
            crate::handlers::hosts::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("groups") => {
            crate::handlers::groups::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("setting") => {
            crate::handlers::settings::handle(ctx, r, m, Some(&body)).await
        }
        (r, m) if r.starts_with("sub/") => {
            crate::handlers::sub::handle(ctx, r, m, Some(&body)).await
        }

        _ => Err(ApiError::NotFound),
    }
}

fn id_from(route: &str, prefix: &str) -> Result<i64, ApiError> {
    route
        .trim_start_matches(prefix)
        .trim_end_matches('/')
        .parse()
        .map_err(|_| ApiError::bad_request("invalid id"))
}
