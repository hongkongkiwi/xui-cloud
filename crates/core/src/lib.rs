//! Platform-agnostic core for the xui-cloud control panel.
//!
//! The control panel is the same product on both targets; only storage and
//! transport differ. This crate holds the models, the wire contract and the
//! traits each platform adapter implements:
//!
//! - `Store`           — persistence (D1 on Workers, SQLite in Docker)
//! - `HttpTransport`   — outbound calls to a remote node (fetch on Workers,
//!                       reqwest in Docker)
//! - `Clock`           — wall clock
//!
//! Nothing here depends on a runtime, so both adapters share one behavior.

pub mod auth;
pub mod billing;
pub mod error;
pub mod handlers;
pub mod http;
pub mod lifecycle;
pub mod models;
pub mod providers;
pub mod routing;
pub mod routes;
pub mod security;
pub mod tenant;
pub mod store;
pub mod transport;

pub use error::ApiError;
pub use models::Json;

/// The envelope every 3x-ui endpoint returns.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Envelope<T> {
    pub success: bool,
    pub msg: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obj: Option<T>,
}

impl<T> Envelope<T> {
    pub fn ok(obj: T) -> Self {
        Self {
            success: true,
            msg: String::new(),
            obj: Some(obj),
        }
    }

    pub fn ok_msg(msg: impl Into<String>, obj: T) -> Self {
        Self {
            success: true,
            msg: msg.into(),
            obj: Some(obj),
        }
    }
}

/// `{ items, total }` list response used by paged endpoints.
#[derive(Debug, serde::Serialize)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub total: i64,
}

impl<T> Paged<T> {
    pub fn new(items: Vec<T>, total: i64) -> Self {
        Self { items, total }
    }
}

/// Shared `{ page, pageSize }` query shape, 1-indexed.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paging {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl Paging {
    pub fn limit(&self) -> i64 {
        self.page_size.unwrap_or(50).clamp(1, 500)
    }

    pub fn offset(&self) -> i64 {
        (self.page.unwrap_or(1).max(1) - 1) * self.limit()
    }
}

/// Diagnostics hook. The adapters print this (`tracing` / `console_log`);
/// core stays dependency-free so it can build for wasm and native alike.
pub fn log_warn(msg: &str) {
    #[cfg(feature = "std-log")]
    eprintln!("{msg}");
    #[cfg(not(feature = "std-log"))]
    let _ = msg;
}
