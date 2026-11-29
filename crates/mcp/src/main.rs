//! MCP server for xui-cloud.
//!
//! Speaks MCP over stdio (newline-delimited JSON-RPC 2.0) and is a **thin
//! client** of the panel's `/panel/api/*` compatibility API: it holds no
//! state and inherits the tenant scope of the API key it is given.
//!
//! Security: the key comes from `XUI_API_KEY` or `--api-key`, is never
//! logged, never echoed in tool output, and is only sent as a bearer token.

mod client;
mod protocol;
mod tools;

use std::io::{BufRead, Write};

use protocol::{JsonRpcRequest, JsonRpcResponse};
use tracing::{error, info};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let base_url = std::env::var("XUI_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:2053".into());
    let args: Vec<String> = std::env::args().collect();
    let api_key = args
        .iter()
        .position(|a| a == "--api-key")
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| std::env::var("XUI_API_KEY").ok())
        .unwrap_or_default();

    let client = client::PanelClient::new(base_url.clone(), api_key);
    info!("xui-mcp connected to {}", base_url);

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }

        let req: JsonRpcRequest = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                error!("bad request: {e}");
                let resp = JsonRpcResponse::error(
                    serde_json::Value::Null,
                    -32700,
                    "parse error",
                );
                let _ = writeln!(stdout, "{}", serde_json::to_string(&resp).unwrap());
                let _ = stdout.flush();
                continue;
            }
        };

        let resp = protocol::handle(&client, req).await;
        let _ = writeln!(stdout, "{}", serde_json::to_string(&resp).unwrap());
        let _ = stdout.flush();
    }
}
