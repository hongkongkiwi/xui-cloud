//! Cloudflare Workers adapter: D1 store, fetch transport, HTTP edge.
//!
//! This deployment is panel-only by construction: it has no co-located core,
//! so it always requires at least one reachable node.

// Cloudflare Workers runtime APIs (fetch, D1, event handlers) exist only for
// `wasm32-unknown-unknown`. A native `cargo test --workspace` names this crate
// anyway, so on native the Wasm-only surface is compiled out rather than
// failing the workspace.
mod error;
mod store;

use serde_json::Value;
use worker::*;
use xui_core::auth::Session;
use xui_core::error::ApiError;
use xui_core::http::{dispatch, ApiRequest, ApiResponse};
use xui_core::routes::Ctx;
use xui_core::security;
#[cfg(target_arch = "wasm32")]
use xui_core::store::Store;
use xui_core::transport::HttpTransport;

pub use store::D1Store;

/// Cloudflare `fetch` implementation of the node transport.
pub struct FetchTransport;

#[cfg(target_arch = "wasm32")]
#[async_trait::async_trait(?Send)]
impl HttpTransport for FetchTransport {
    async fn request(
        &self,
        method: &str,
        url: &str,
        bearer: Option<&str>,
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> std::result::Result<(u16, Vec<u8>), ApiError> {
        let method = match method {
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "DELETE" => Method::Delete,
            _ => Method::Get,
        };
        let mut init = RequestInit::new();
        init.with_method(method);
        let mut headers = Headers::new();
        headers.set("Content-Type", "application/json").map_err(error::map)?;
        if let Some(t) = bearer {
            headers
                .set("Authorization", &format!("Bearer {t}"))
                .map_err(error::map)?;
        }
        init.with_headers(headers);
        if let Some(b) = body {
            init.with_body(Some(wasm_bindgen::JsValue::from_str(
                &String::from_utf8_lossy(b),
            )));
        }
        let req = Request::new_with_init(url, &init).map_err(error::map)?;
        let mut resp = Fetch::Request(req).send().await.map_err(error::map)?;
        let status = resp.status_code();
        let bytes = resp.bytes().await.map_err(error::map)?;
        let _ = timeout_ms;
        Ok((status, bytes))
    }

    async fn sleep_ms(&self, ms: u64) {
        // Workers have a setTimeout-backed async delay; awaiting it yields to
        // the isolate instead of blocking it.
        worker::Delay::from(std::time::Duration::from_millis(ms)).await;
    }

    async fn provider_request(
        &self,
        method: &str,
        url: &str,
        api_key: &str,
        idempotency: Option<&str>,
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> std::result::Result<(u16, Vec<u8>), ApiError> {
        self.provider_call(method, url, api_key, idempotency, None, body, timeout_ms)
            .await
    }

    async fn provider_request_confirmed(
        &self,
        method: &str,
        url: &str,
        api_key: &str,
        confirm: Option<&str>,
        idempotency: Option<&str>,
        timeout_ms: u64,
    ) -> std::result::Result<(u16, Vec<u8>), ApiError> {
        self.provider_call(method, url, api_key, idempotency, confirm, None, timeout_ms)
            .await
    }
}

impl FetchTransport {
    async fn provider_call(
        &self,
        method: &str,
        url: &str,
        api_key: &str,
        idempotency: Option<&str>,
        confirm: Option<&str>,
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> std::result::Result<(u16, Vec<u8>), ApiError> {
        let method = match method {
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "DELETE" => Method::Delete,
            "PATCH" => Method::Patch,
            _ => Method::Get,
        };
        let mut init = RequestInit::new();
        init.with_method(method);
        let mut headers = Headers::new();
        headers.set("Accept", "application/json").map_err(error::map)?;
        headers.set("X-API-Key", api_key).map_err(error::map)?;
        if let Some(key) = idempotency {
            headers.set("Idempotency-Key", key).map_err(error::map)?;
        }
        if let Some(id) = confirm {
            headers.set("X-Confirm-Delete", id).map_err(error::map)?;
        }
        if body.is_some() {
            headers
                .set("Content-Type", "application/json")
                .map_err(error::map)?;
        }
        init.with_headers(headers);
        if let Some(b) = body {
            init.with_body(Some(wasm_bindgen::JsValue::from_str(
                &String::from_utf8_lossy(b),
            )));
        }
        let req = Request::new_with_init(url, &init).map_err(error::map)?;
        let mut resp = Fetch::Request(req).send().await.map_err(error::map)?;
        let status = resp.status_code();
        let bytes = resp.bytes().await.map_err(error::map)?;
        let _ = timeout_ms;
        Ok((status, bytes))
    }
}

#[cfg(target_arch = "wasm32")]
#[event(fetch)]
async fn fetch(mut req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let db = match env.d1("DB") {
        Ok(db) => db,
        Err(e) => return error_response(ApiError::storage(e.to_string())),
    };
    let store = D1Store::new(db);
    let transport = FetchTransport;
    let secret = env
        .var("SESSION_SECRET")
        .map(|v| v.to_string())
        .unwrap_or_default();
    if secret.is_empty() {
        return error_response(ApiError::storage("SESSION_SECRET is not configured"));
    }

    let route = route_of(&req);
    let method = req.method().to_string();

    if method == "POST" {
        let limit = security::body_limit(&route);
        if let Ok(Some(len)) = req.headers().get("Content-Length") {
            if let Ok(n) = len.parse::<usize>() {
                if n > limit {
                    return error_response(ApiError::bad_request("request body too large"));
                }
            }
        }
    }

    let session = session_from(&req, &secret);
    let tenant_id = match session.as_ref().map(|s| s.tenant_id) {
        Some(t) => Some(t),
        None => bearer_tenant(&store, &req).await,
    };

    let body = if method == "POST" {
        let text = req.text().await.unwrap_or_default();
        if text.is_empty() {
            None
        } else {
            serde_json::from_str::<Value>(&text).ok()
        }
    } else {
        None
    };

    let ctx = Ctx::new(&store, &transport, &secret, 0);
    let resp = dispatch(
        &ctx,
        ApiRequest {
            method,
            route: route.clone(),
            body,
            session,
            tenant_id,
        },
    )
    .await;

    let mut out = Response::from_json(&resp.body)?;
    for (k, v) in security::SECURITY_HEADERS {
        let _ = out.headers_mut().set(k, v);
    }
    if route == "login" {
        if let Some(token) = resp
            .body
            .get("obj")
            .and_then(|o| o.get("token"))
            .and_then(|t| t.as_str())
        {
            let _ = out.headers_mut().append(
                "Set-Cookie",
                &session_cookie(token),
            );
        }
    }
    if route == "logout" {
        let _ = out
            .headers_mut()
            .append("Set-Cookie", &session_cookie(""));
    }
    Ok(out)
}

/// HttpOnly, Secure session cookie carrying the signed token.
pub fn session_cookie(token: &str) -> String {
    if token.is_empty() {
        "xui_cloud_session=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0".to_string()
    } else {
        format!("xui_cloud_session={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=28800")
    }
}

#[cfg(target_arch = "wasm32")]
#[event(scheduled)]
async fn scheduled(_e: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    let Ok(db) = env.d1("DB") else { return };
    let store = D1Store::new(db);
    let transport = FetchTransport;
    let secret = env
        .var("SESSION_SECRET")
        .map(|v| v.to_string())
        .unwrap_or_default();
    let ctx = Ctx::new(&store, &transport, &secret, 0);
    // Reconcile dynamic nodes: spin up wanted ones, release idle ones.
    match xui_core::handlers::provisions::reconcile_all(&ctx).await {
        Ok(actions) => {
            for (node, reason) in actions {
                if reason != "wanted" {
                    console_log!("lifecycle node={node}: {reason}");
                }
            }
        }
        Err(e) => console_log!("lifecycle cycle failed: {e}"),
    }

    match xui_core::routes::heartbeat_all(&ctx).await {
        Ok(results) => {
            for (name, res) in results {
                if let Err(e) = res {
                    console_log!("heartbeat {name}: {e}");
                }
            }
        }
        Err(e) => console_log!("heartbeat cycle failed: {e}"),
    }
}

/// Resolve the API route by stripping the compatibility prefix.
#[cfg(target_arch = "wasm32")]
fn route_of(req: &Request) -> String {
    let path = req.path();
    let path = path.trim_start_matches('/');
    let path = path
        .strip_prefix("panel/api/")
        .or_else(|| path.strip_prefix("api/"))
        .unwrap_or(path);
    path.trim_end_matches('/').to_string()
}

#[cfg(target_arch = "wasm32")]
fn session_from(req: &Request, secret: &str) -> Option<Session> {
    let cookie = req.headers().get("Cookie").ok().flatten()?;
    let token = cookie
        .split(';')
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| *k == "xui_cloud_session")
        .map(|(_, v)| v)?;
    xui_core::auth::verify(secret, token)
}

/// Resolve a tenant from a hashed API key presented as a bearer token.
#[cfg(target_arch = "wasm32")]
async fn bearer_tenant(store: &D1Store, req: &Request) -> Option<i64> {
    let header = req.headers().get("Authorization").ok().flatten()?;
    let token = header.trim_start_matches("Bearer ").trim();
    if token.is_empty() {
        return None;
    }
    let hash = security::key_hash(token);
    match store.api_key_resolve(&hash).await {
        Ok(Some(k)) if k.enabled => {
            let _ = store.api_key_touch(k.id, xui_core::auth::now_secs()).await;
            Some(k.tenant_id)
        }
        _ => None,
    }
}

#[cfg(target_arch = "wasm32")]
fn error_response(err: ApiError) -> Result<Response> {
    let r: ApiResponse = err.into();
    let mut out = Response::from_json(&r.body)?;
    for (k, v) in security::SECURITY_HEADERS {
        let _ = out.headers_mut().set(k, v);
    }
    Ok(out)
}
