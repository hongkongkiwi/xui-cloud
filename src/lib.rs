use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use worker::*;

mod auth;
mod error;
mod models;
mod nodes;
mod routes;
mod util;

pub use error::ApiError;

/// Per-request state shared by every handler.
pub struct AppState {
    pub env: Env,
    pub db: D1Database,
}

impl AppState {
    pub fn from_env(env: Env) -> Result<Self> {
        let db = env.d1("DB")?;
        Ok(Self { env, db })
    }
}

/// Envelope every panel endpoint returns, matching the 3x-ui wire contract:
/// `{"success": bool, "msg": string, "obj": T}`.
#[derive(Debug, Serialize, Deserialize)]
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

pub fn ok<T: Serialize>(obj: T) -> Result<Response> {
    Response::from_json(&Envelope::ok(obj))
}

pub fn ok_msg<T: Serialize>(msg: impl Into<String>, obj: T) -> Result<Response> {
    Response::from_json(&Envelope::ok_msg(msg, obj))
}

pub fn fail(msg: impl Into<String>) -> Result<Response> {
    Response::from_json(&Envelope::<serde_json::Value> {
        success: false,
        msg: msg.into(),
        obj: None,
    })
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    console_log!("{} {}", req.method().to_string(), req.path());

    let state = match AppState::from_env(env) {
        Ok(s) => s,
        Err(e) => return fail(format!("binding error: {e}")),
    };

    match routes::dispatch(&state, req).await {
        Ok(resp) => Ok(resp),
        Err(api_err) => {
            console_error!("request failed: {}", api_err);
            fail(api_err.to_string())
        }
    }
}

#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    let db = match env.d1("DB") {
        Ok(db) => db,
        Err(e) => {
            console_error!("no DB binding for cron: {e}");
            return;
        }
    };
    if let Err(e) = nodes::heartbeat_all(&env, &db).await {
        console_error!("heartbeat cycle failed: {e}");
    }
}

/// Aggregated counters used by the dashboard summary cards.
#[derive(Debug, Default, Serialize)]
pub struct Totals {
    pub inbound: usize,
    pub client: usize,
    pub online: usize,
    pub active: usize,
    pub disabled: usize,
    pub depleted: usize,
    pub traffic_up: i64,
    pub traffic_down: i64,
}

pub fn now_secs() -> i64 {
    (worker::Date::now().as_millis() / 1000) as i64
}

pub type JsonMap = HashMap<String, serde_json::Value>;
