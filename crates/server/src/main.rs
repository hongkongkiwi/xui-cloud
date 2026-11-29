//! Native server adapter: Axum + SQLite + reqwest, for Docker deployments.
//!
//! Unlike the Workers target this one *can* manage a co-located Xray core.
//! The core is optional: with none configured the panel behaves exactly like
//! the Workers build, so a host can run as a pure control plane too.

mod config;
mod sqlite;
mod transport;

use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::{OriginalUri, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Router,
};
use serde_json::Value;
use xui_core::auth::Session;
use xui_core::http::{dispatch, ApiRequest};
use xui_core::routes::Ctx;
use xui_core::security;
use xui_core::store::Store;

use config::Config;
use sqlite::SqliteStore;
use transport::ReqwestTransport;

pub struct AppState {
    pub store: SqliteStore,
    pub transport: ReqwestTransport,
    pub secret: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let cfg = Config::from_env();

    // Container healthcheck: prove the DB opens and migrations apply, then exit.
    if std::env::args().any(|a| a == "--health") {
        let store = SqliteStore::connect(&cfg.database_url).await?;
        store.ping().await?;
        println!("ok");
        return Ok(());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    if cfg.session_secret.len() < 16 {
        eprintln!("SESSION_SECRET must be set to at least 16 characters");
        std::process::exit(1);
    }

    let store = SqliteStore::connect(&cfg.database_url).await?;
    store.migrate(cfg.migrations_dir.as_deref()).await?;

    let state = Arc::new(AppState {
        store,
        transport: ReqwestTransport::new(cfg.node_timeout_ms),
        secret: cfg.session_secret.clone(),
    });

    let app = Router::new().fallback(any(handle)).with_state(state.clone());

    // Reconcile dynamic nodes on an interval, alongside the panel's own work.
    let scheduler = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            tick.tick().await;
            let ctx = Ctx::new(
                &scheduler.store,
                &scheduler.transport,
                &scheduler.secret,
                0,
            );
            match xui_core::handlers::provisions::reconcile_all(&ctx).await {
                Ok(actions) => {
                    for (node, reason) in actions {
                        if reason != "wanted" {
                            tracing::info!("lifecycle node={node}: {reason}");
                        }
                    }
                }
                Err(e) => tracing::warn!("lifecycle cycle failed: {e}"),
            }
            match xui_core::routes::heartbeat_all(&ctx).await {
                Ok(_) => {}
                Err(e) => tracing::warn!("heartbeat cycle failed: {e}"),
            }
        }
    });

    let listener = tokio::net::TcpListener::bind(&cfg.bind).await?;
    tracing::info!("xui-server listening on {}", cfg.bind);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}

/// One handler for the whole compatibility API, mirroring the Worker edge.
async fn handle(
    State(state): State<Arc<AppState>>,
    OriginalUri(uri): OriginalUri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let route = route_from(uri.path());
    let limit = security::body_limit(&route);
    if body.len() > limit {
        return (StatusCode::PAYLOAD_TOO_LARGE, "request body too large").into_response();
    }

    let session = session_from(&headers, &state.secret);
    let tenant_id = match session.as_ref().map(|s| s.tenant_id) {
        Some(t) => Some(t),
        None => bearer_tenant(&state, &headers).await,
    };

    let body = if body.is_empty() {
        None
    } else {
        serde_json::from_slice::<Value>(&body).ok()
    };

    let ctx = Ctx::new(&state.store, &state.transport, &state.secret, 0);
    let resp = dispatch(
        &ctx,
        ApiRequest {
            method: method.as_str().to_string(),
            route: route.clone(),
            body,
            session,
            tenant_id,
        },
    )
    .await;

    let payload = serde_json::to_vec(&resp.body).unwrap_or_default();
    let mut out = Response::new(axum::body::Body::from(payload));
    *out.status_mut() =
        StatusCode::from_u16(resp.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    for (k, v) in security::SECURITY_HEADERS {
        if let Ok(name) = axum::http::HeaderName::try_from(*k) {
            if let Ok(value) = axum::http::HeaderValue::try_from(*v) {
                out.headers_mut().insert(name, value);
            }
        }
    }
    if route == "login" {
        if let Some(token) = resp
            .body
            .get("obj")
            .and_then(|o| o.get("token"))
            .and_then(|t| t.as_str())
        {
            append_cookie(&mut out, &session_cookie(token));
        }
    }
    if route == "logout" {
        append_cookie(&mut out, &session_cookie(""));
    }
    out
}

fn append_cookie(out: &mut Response, cookie: &str) {
    if let Ok(value) = axum::http::HeaderValue::try_from(cookie) {
        out.headers_mut().append(
            axum::http::header::SET_COOKIE,
            value,
        );
    }
}

/// HttpOnly, Secure session cookie carrying the signed token.
fn session_cookie(token: &str) -> String {
    if token.is_empty() {
        "xui_cloud_session=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0".to_string()
    } else {
        format!("xui_cloud_session={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=28800")
    }
}

fn route_from(path: &str) -> String {
    let path = path.trim_start_matches('/');
    let path = path
        .strip_prefix("panel/api/")
        .or_else(|| path.strip_prefix("api/"))
        .unwrap_or(path);
    path.trim_end_matches('/').to_string()
}

fn session_from(headers: &HeaderMap, secret: &str) -> Option<Session> {
    let cookie = headers.get("cookie")?.to_str().ok()?;
    let token = cookie
        .split(';')
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| *k == "xui_cloud_session")
        .map(|(_, v)| v)?;
    xui_core::auth::verify(secret, token)
}

async fn bearer_tenant(state: &AppState, headers: &HeaderMap) -> Option<i64> {
    let header = headers.get("authorization")?.to_str().ok()?;
    let token = header.trim_start_matches("Bearer ").trim();
    if token.is_empty() {
        return None;
    }
    let hash = security::key_hash(token);
    match state.store.api_key_resolve(&hash).await {
        Ok(Some(k)) if k.enabled => {
            let _ = state
                .store
                .api_key_touch(k.id, xui_core::auth::now_secs())
                .await;
            Some(k.tenant_id)
        }
        _ => None,
    }
}
