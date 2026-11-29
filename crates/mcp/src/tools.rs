//! MCP tool definitions and dispatch.
//!
//! Tools are the panel operations an AI agent may perform. Writes are
//! explicit and narrow; nothing here can mint keys, change plans or delete a
//! tenant, so an agent credential cannot escalate itself.

use serde_json::{json, Value};

use crate::client::PanelClient;

/// Tool catalogue advertised through `tools/list`.
pub fn definitions() -> Vec<Value> {
    vec![
        tool(
            "list_nodes",
            "List managed nodes with status, versions, load and last error",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "node_status",
            "Probe one node and return live status",
            json!({
                "type": "object",
                "properties": { "id": { "type": "integer" } },
                "required": ["id"]
            }),
        ),
        tool(
            "restart_xray",
            "Restart the Xray core on one node",
            json!({
                "type": "object",
                "properties": { "id": { "type": "integer" } },
                "required": ["id"]
            }),
        ),
        tool(
            "list_inbounds",
            "List inbounds, optionally filtered by node",
            json!({
                "type": "object",
                "properties": {
                    "nodeId": { "type": "integer" },
                    "page": { "type": "integer" },
                    "pageSize": { "type": "integer" }
                }
            }),
        ),
        tool(
            "list_clients",
            "List clients, optionally filtered by email substring",
            json!({
                "type": "object",
                "properties": {
                    "search": { "type": "string" },
                    "page": { "type": "integer" },
                    "pageSize": { "type": "integer" }
                }
            }),
        ),
        tool(
            "client_traffic",
            "Traffic usage for one client",
            json!({
                "type": "object",
                "properties": { "email": { "type": "string" } },
                "required": ["email"]
            }),
        ),
        tool(
            "create_client",
            "Create a client and attach it to an inbound",
            json!({
                "type": "object",
                "properties": {
                    "email": { "type": "string" },
                    "inboundId": { "type": "integer" },
                    "totalGb": { "type": "integer" },
                    "expiryTime": { "type": "integer" }
                },
                "required": ["email"]
            }),
        ),
        tool(
            "reset_client_traffic",
            "Reset the traffic counter for a client",
            json!({
                "type": "object",
                "properties": { "email": { "type": "string" } },
                "required": ["email"]
            }),
        ),
        tool(
            "subscription_status",
            "Current subscription, plan limits and days remaining",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "usage",
            "Metered usage for the current billing period",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "list_providers",
            "Provisioning providers this panel can drive",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "list_provisions",
            "Node provisions with mode (static/dynamic), provider state and last error",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "node_up",
            "Spin a provisioned node up now",
            json!({
                "type": "object",
                "properties": { "nodeId": { "type": "integer" } },
                "required": ["nodeId"]
            }),
        ),
        tool(
            "node_down",
            "Release a provisioned node now",
            json!({
                "type": "object",
                "properties": { "nodeId": { "type": "integer" } },
                "required": ["nodeId"]
            }),
        ),
        tool(
            "list_outbounds",
            "Egress definitions (direct, interface, http, socks5, wireguard)",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "routing_preview",
            "Generated Xray routing config for a node",
            json!({
                "type": "object",
                "properties": { "nodeId": { "type": "integer" } },
                "required": ["nodeId"]
            }),
        ),
    ]
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema
    })
}

pub async fn call(client: &PanelClient, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "list_nodes" => client.get("nodes/list").await,
        "node_status" => {
            let id = int(args, "id")?;
            client.post(&format!("nodes/probe/{id}"), json!({})).await
        }
        "restart_xray" => {
            let id = int(args, "id")?;
            client
                .post(&format!("nodes/restartXray/{id}"), json!({}))
                .await
        }
        "list_inbounds" => {
            let mut route = String::from("inbounds/list");
            let mut q = Vec::new();
            if let Some(n) = args.get("nodeId").and_then(|v| v.as_i64()) {
                q.push(format!("nodeId={n}"));
            }
            if let Some(p) = args.get("page").and_then(|v| v.as_i64()) {
                q.push(format!("page={p}"));
            }
            if let Some(s) = args.get("pageSize").and_then(|v| v.as_i64()) {
                q.push(format!("pageSize={s}"));
            }
            if !q.is_empty() {
                route.push('?');
                route.push_str(&q.join("&"));
            }
            client.get(&route).await
        }
        "list_clients" => {
            let search = args
                .get("search")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            client
                .get(&format!("clients/list?search={}", urlencode(search)))
                .await
        }
        "client_traffic" => {
            let email = str_arg(args, "email")?;
            client
                .get(&format!("clients/traffic/{}", urlencode(&email)))
                .await
        }
        "create_client" => {
            let email = str_arg(args, "email")?;
            let mut body = json!({ "email": email, "enable": true });
            if let Some(v) = args.get("totalGb") {
                body["totalGb"] = v.clone();
            }
            if let Some(v) = args.get("expiryTime") {
                body["expiryTime"] = v.clone();
            }
            let created = client.post("clients/add", body).await?;
            if let Some(inbound) = args.get("inboundId").and_then(|v| v.as_i64()) {
                client
                    .post(
                        &format!("clients/{}/attach", urlencode(&email)),
                        json!({ "inboundId": inbound }),
                    )
                    .await?;
            }
            Ok(created)
        }
        "reset_client_traffic" => {
            let email = str_arg(args, "email")?;
            client
                .post(
                    &format!("clients/resetTraffic/{}", urlencode(&email)),
                    json!({}),
                )
                .await
        }
        "subscription_status" => client.get("subscriptions").await,
        "usage" => client.get("usage").await,
        "list_providers" => client.get("providers").await,
        "list_provisions" => client.get("provisions").await,
        "node_up" => {
            let id = int(args, "nodeId")?;
            client
                .post(&format!("provisions/{id}/up"), json!({}))
                .await
        }
        "node_down" => {
            let id = int(args, "nodeId")?;
            client
                .post(&format!("provisions/{id}/down"), json!({}))
                .await
        }
        "list_outbounds" => client.get("outbounds").await,
        "routing_preview" => {
            let id = int(args, "nodeId")?;
            client.get(&format!("routing/preview/{id}")).await
        }
        other => Err(format!("unknown tool {other}")),
    }
}

fn int(args: &Value, key: &str) -> Result<i64, String> {
    args.get(key)
        .and_then(|v| v.as_i64())
        .ok_or_else(|| format!("missing integer argument `{key}`"))
}

fn str_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("missing string argument `{key}`"))
}

/// Percent-encode a path segment so a crafted email cannot alter the route.
fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'@' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::urlencode;

    #[test]
    fn encodes_path_traversal_and_slashes() {
        assert_eq!(urlencode("../../admin"), "..%2F..%2Fadmin");
        assert_eq!(urlencode("a?b=c"), "a%3Fb%3Dc");
        assert_eq!(urlencode("user@host"), "user@host");
    }
}
