//! Minimal JSON-RPC 2.0 / MCP types and request handling.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::client::PanelClient;
use crate::tools;

pub use serde_json::Value as Json;

#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Serialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl JsonRpcResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn error(id: Value, code: i64, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

pub async fn handle(client: &PanelClient, req: JsonRpcRequest) -> JsonRpcResponse {
    let id = req.id.unwrap_or(Value::Null);
    match req.method.as_str() {
        "initialize" => JsonRpcResponse::ok(
            id,
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "xui-mcp", "version": "0.1.0" }
            }),
        ),
        "tools/list" => JsonRpcResponse::ok(
            id,
            json!({ "tools": tools::definitions() }),
        ),
        "tools/call" => {
            let name = req
                .params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let args = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match tools::call(client, &name, &args).await {
                Ok(v) => JsonRpcResponse::ok(
                    id,
                    json!({ "content": [{ "type": "text", "text": v.to_string() }] }),
                ),
                Err(e) => JsonRpcResponse::error(id, -32000, e),
            }
        }
        "ping" => JsonRpcResponse::ok(id, json!({})),
        other => JsonRpcResponse::error(id, -32601, format!("unknown method {other}")),
    }
}
