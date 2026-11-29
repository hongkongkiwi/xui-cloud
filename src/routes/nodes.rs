use worker::*;

use crate::auth::Session;
use crate::error::ApiError;
use crate::models::Node;
use crate::nodes::NodeClient;

/// Require an authenticated panel session for a mutating/reading API call.
pub fn require_session(state: &crate::AppState, req: &Request) -> Result<Session, ApiError> {
    Session::from_request(&state.env, req).ok_or(ApiError::Unauthorized)
}

pub async fn handle(state: &crate::AppState, req: Request, route: &str) -> Result<Response> {
    require_session(state, &req)?;
    let method = req.method();

    match (route, method) {
        ("nodes", Method::Get) | ("nodes/list", Method::Get) => {
            let nodes = Node::list(&state.db).await?;
            let views: Vec<_> = nodes.iter().map(|n| n.view()).collect();
            crate::ok(views)
        }

        (r, Method::Get) if r.starts_with("nodes/get/") => {
            let id: i64 = r
                .trim_start_matches("nodes/get/")
                .parse()
                .map_err(|_| ApiError::BadRequest("invalid id".into()))?;
            match Node::get(&state.db, id).await? {
                Some(n) => crate::ok(n.view()),
                None => crate::fail("node not found"),
            }
        }

        ("nodes/add", Method::Post) => {
            let body = crate::util::json::body_json::<NodeMutation>(req).await?;
            if body.api_token.as_deref().unwrap_or("").is_empty() && body.tls_verify_mode != "mtls" {
                return crate::fail("apiToken is required unless mtls is enabled");
            }
            let now = crate::now_secs();
            let scheme = body.scheme();
            let base_path = body.base_path();
            state
                .db
                .prepare(
                    "INSERT INTO nodes (name, remark, scheme, address, port, base_path, api_token, \
                     enable, allow_private_address, tls_verify_mode, pinned_cert_sha256, \
                     inbound_sync_mode, inbound_tags, outbound_tag, status, created_at, updated_at) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,'unknown',?15,?15)",
                )
                .bind(&[
                    body.name.into(),
                    body.remark.into(),
                    scheme.into(),
                    body.address.into(),
                    body.port.into(),
                    base_path.into(),
                    body.api_token.clone().unwrap_or_default().into(),
                    (body.enable as i64).into(),
                    (body.allow_private_address as i64).into(),
                    if body.tls_verify_mode.is_empty() { "verify".to_string() } else { body.tls_verify_mode.clone() }.into(),
                    body.pinned_cert_sha256.into(),
                    if body.inbound_sync_mode.is_empty() { "all".to_string() } else { body.inbound_sync_mode.clone() }.into(),
                    serde_json::to_string(&body.inbound_tags).unwrap_or_else(|_| "[]".into()).into(),
                    body.outbound_tag.into(),
                    now.into(),
                ])?
                .run()
                .await?;
            crate::ok_msg("node created", serde_json::Value::Null)
        }

        ("nodes/test", Method::Post) => {
            let body = crate::util::json::body_json::<ProbeRequest>(req).await?;
            let node = Node::get(&state.db, body.id).await?.ok_or(ApiError::NotFound)?;
            let client = NodeClient::new(&node);
            match client.status().await {
                Ok(patch) => {
                    node.probe_and_store(&state.db).await?;
                    crate::ok(serde_json::json!({ "online": true, "patch": patch }))
                }
                Err(e) => crate::ok(serde_json::json!({ "online": false, "error": e.to_string() })),
            }
        }

        (r, Method::Post) if r.starts_with("nodes/probe/") => {
            let id: i64 = r
                .trim_start_matches("nodes/probe/")
                .parse()
                .map_err(|_| ApiError::BadRequest("invalid id".into()))?;
            let node = Node::get(&state.db, id)
                .await?
                .ok_or(ApiError::NotFound)?;
            let client = NodeClient::new(&node);
            match client.status().await {
                Ok(patch) => {
                    node.probe_and_store(&state.db).await?;
                    crate::ok(serde_json::json!({ "online": true, "patch": patch }))
                }
                Err(e) => crate::ok(serde_json::json!({ "online": false, "error": e.to_string() })),
            }
        }

        (r, Method::Post) if r.starts_with("nodes/del/") => {
            let id: i64 = r
                .trim_start_matches("nodes/del/")
                .parse()
                .map_err(|_| ApiError::BadRequest("invalid id".into()))?;
            state
                .db
                .prepare("DELETE FROM nodes WHERE id = ?1")
                .bind(&[id.into()])?
                .run()
                .await?;
            crate::ok_msg("node deleted", serde_json::Value::Null)
        }

        (r, Method::Post) if r.starts_with("nodes/setEnable/") => {
            let id: i64 = r
                .trim_start_matches("nodes/setEnable/")
                .parse()
                .map_err(|_| ApiError::BadRequest("invalid id".into()))?;
            let body = crate::util::json::body_json::<serde_json::Value>(req).await?;
            let enable = body.get("enable").and_then(|v| v.as_bool()).unwrap_or(false);
            state
                .db
                .prepare("UPDATE nodes SET enable = ?1, updated_at = ?2 WHERE id = ?3")
                .bind(&[(enable as i64).into(), crate::now_secs().into(), id.into()])?
                .run()
                .await?;
            crate::ok_msg("saved", serde_json::Value::Null)
        }

        _ => crate::fail("not found"),
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NodeMutation {
    pub name: String,
    pub remark: String,
    pub scheme: String,
    pub address: String,
    pub port: i64,
    pub base_path: String,
    pub api_token: Option<String>,
    pub clear_api_token: bool,
    pub enable: bool,
    pub allow_private_address: bool,
    pub tls_verify_mode: String,
    pub pinned_cert_sha256: String,
    pub inbound_sync_mode: String,
    pub inbound_tags: Vec<String>,
    pub outbound_tag: String,
}

impl Default for NodeMutation {
    fn default() -> Self {
        Self {
            name: String::new(),
            remark: String::new(),
            scheme: "https".into(),
            address: String::new(),
            port: 2053,
            base_path: "/".into(),
            api_token: None,
            clear_api_token: false,
            enable: true,
            allow_private_address: false,
            tls_verify_mode: "verify".into(),
            pinned_cert_sha256: String::new(),
            inbound_sync_mode: "all".into(),
            inbound_tags: Vec::new(),
            outbound_tag: String::new(),
        }
    }
}

impl NodeMutation {
    fn scheme(&self) -> String {
        if self.scheme.is_empty() { "https".into() } else { self.scheme.clone() }
    }
    fn base_path(&self) -> String {
        if self.base_path.is_empty() { "/".into() } else { self.base_path.clone() }
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProbeRequest {
    id: i64,
}
