mod error;
mod store;

use worker::*;
use xui_core::error::ApiError;
use xui_core::models::Node;
use xui_core::store::Store;
use xui_core::transport::{HttpTransport, NodeClient};

pub use store::D1Store;

#[event(fetch)]
async fn fetch(_req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let db = env.d1("DB")?;
    let store = D1Store::new(db);
    let nodes = store.nodes().await.map_err(|e| Error::RustError(e.to_string()))?;
    Response::from_json(&serde_json::json!({ "ok": true, "nodes": nodes.len() }))
}

#[event(scheduled)]
async fn scheduled(_e: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
    let Ok(db) = env.d1("DB") else { return };
    let store = D1Store::new(db);
    let Ok(nodes) = store.nodes().await else { return };
    let transport = FetchTransport;
    for n in nodes.iter().filter(|n| n.enable) {
        let client = NodeClient::new(n, &transport);
        match client.status().await {
            Ok((patch, _)) => { let _ = store.node_apply_heartbeat(n.id, &patch).await; }
            Err(e) => { let _ = store.node_mark_offline(n.id, &e.to_string()).await; }
        }
    }
}

/// Cloudflare `fetch` implementation of the node transport.
pub struct FetchTransport;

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
            headers.set("Authorization", &format!("Bearer {t}")).map_err(error::map)?;
        }
        init.with_headers(headers);
        if let Some(b) = body {
            init.with_body(Some(wasm_bindgen::JsValue::from_str(
                &String::from_utf8_lossy(b),
            )));
        }
        let req = Request::new_with_init(url, &init).map_err(error::map)?;
        let mut resp = Fetch::Request(req).send().await.map_err(error::map)?;
        let _ = timeout_ms;
        let body = resp.bytes().await.map_err(error::map)?;
        Ok((resp.status_code(), body))
    }
}
