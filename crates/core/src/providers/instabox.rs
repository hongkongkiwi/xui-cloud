//! InstaBox (`instabox.sh`) adapter.
//!
//! Written against the documented REST API:
//!
//! - base `https://api.instabox.sh`
//! - auth `X-API-Key: <key>` (or `Authorization: Bearer <key>`), keys are `ibk_...`
//! - lifecycle writes need an `Idempotency-Key` header
//! - deletes need `X-Confirm-Delete` (id or exact name), else `409`
//! - errors carry `error.code` and `retryable`; we branch on the code
//!
//! A machine is a Firecracker microVM with outbound egress and a private
//! address, which is why an egress node routes `direct`/`interface` and never
//! expects an inbound listener.

use async_trait::async_trait;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::ApiError;
use crate::security;

use super::{Instance, InstanceState, NodeProvider, ProviderCredentials};

pub struct InstaBox;

const DEFAULT_BASE: &str = "https://api.instabox.sh";

impl InstaBox {
    fn base(creds: &ProviderCredentials) -> &str {
        if creds.base_url.is_empty() {
            DEFAULT_BASE
        } else {
            creds.base_url.trim_end_matches('/')
        }
    }

    /// Deterministic idempotency key so a retried create cannot bill twice.
    fn idempotency_key(op: &str, name: &str) -> String {
        let mut h = Sha256::new();
        h.update(op.as_bytes());
        h.update(b":");
        h.update(name.as_bytes());
        h.finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn state_from(raw: &Value) -> InstanceState {
        let status = raw
            .get("status")
            .or_else(|| raw.get("state"))
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match status.as_str() {
            "running" | "ready" | "started" => InstanceState::Running,
            "creating" | "pending" | "starting" | "resuming" => InstanceState::Creating,
            "stopped" | "suspended" | "paused" | "idle" => InstanceState::Stopped,
            "failed" | "error" => InstanceState::Failed,
            "deleted" | "missing" | "not_found" => InstanceState::NotFound,
            _ => InstanceState::Creating,
        }
    }

    fn instance_from(raw: Value) -> Instance {
        let state = Self::state_from(&raw);
        Instance {
            id: raw
                .get("id")
                .or_else(|| raw.get("machineId"))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            state,
            address: raw
                .get("ip")
                .or_else(|| raw.get("host"))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            cpu: raw
                .get("vcpus")
                .or_else(|| raw.get("cpu"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0),
            mem_pct: 0.0,
            raw,
        }
    }
}

/// One HTTP call with the headers InstaBox expects.
async fn call<T: crate::transport::HttpTransport>(
    transport: &T,
    creds: &ProviderCredentials,
    method: &str,
    path: &str,
    body: Option<Value>,
    idempotency: Option<&str>,
) -> Result<Value, ApiError> {
    let url = format!("{}{}", InstaBox::base(creds), path);
    let payload = body.map(|b| b.to_string());
    let (status, raw) = transport
        .provider_request(
            method,
            &url,
            &creds.api_key,
            idempotency,
            payload.as_deref().map(str::as_bytes),
            30_000,
        )
        .await?;

    let parsed: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(parsed);
    }

    // Branch on the documented error code, not on prose.
    let code = parsed
        .get("error")
        .and_then(|e| e.get("code"))
        .and_then(|c| c.as_str())
        .unwrap_or("unknown");
    let retryable = parsed
        .get("error")
        .and_then(|e| e.get("retryable"))
        .and_then(|r| r.as_bool())
        .unwrap_or(false);

    Err(match (status, code) {
        (401, _) => ApiError::Unauthorized,
        (404, _) => ApiError::NotFound,
        (402, _) => ApiError::Conflict(format!("billing: {code}")),
        (429, _) => ApiError::Conflict(format!("rate limited: {code}")),
        (409, "delete_confirmation_required") => {
            ApiError::Conflict("provider requires explicit delete confirmation".into())
        }
        _ if retryable => ApiError::storage(format!("retryable {code}")),
        _ => ApiError::storage(format!("instabox {status} {code}")),
    })
}

impl InstaBox {
    /// Build with an explicit transport, since this adapter is used from the
    /// scheduler as well as from request handlers.
    pub async fn create_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        template: &str,
        name: &str,
    ) -> Result<Instance, ApiError> {
        let mut body = json!({ "name": name });
        if !template.is_empty() {
            body["template"] = json!(template);
        }
        if !creds.workspace.is_empty() {
            body["workspace"] = json!(creds.workspace);
        }
        let key = InstaBox::idempotency_key("create", name);
        let out = call(
            transport,
            creds,
            "POST",
            "/v1/machines",
            Some(body),
            Some(&key),
        )
        .await?;
        let inst = InstaBox::instance_from(out.get("machine").cloned().unwrap_or(out));
        if inst.id.is_empty() {
            return Err(ApiError::storage("instabox create returned no machine id"));
        }
        Ok(inst)
    }

    pub async fn lifecycle_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        verb: &str,
        id: &str,
    ) -> Result<(), ApiError> {
        let key = InstaBox::idempotency_key(verb, id);
        call(
            transport,
            creds,
            "POST",
            &format!("/v1/machines/{id}/{verb}"),
            Some(json!({})),
            Some(&key),
        )
        .await?;
        Ok(())
    }

    pub async fn destroy_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        id: &str,
    ) -> Result<(), ApiError> {
        // `X-Confirm-Delete` carries the id; without it the API refuses with
        // 409 and deletes nothing. The transport sets it from `confirm`.
        let key = InstaBox::idempotency_key("delete", id);
        let url = format!("{}/v1/machines/{id}", InstaBox::base(creds));
        let (status, raw) = transport
            .provider_request_confirmed("DELETE", &url, &creds.api_key, Some(id), Some(&key), 30_000)
            .await?;
        if (200..300).contains(&status) {
            return Ok(());
        }
        let parsed: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
        let code = parsed
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(|c| c.as_str())
            .unwrap_or("unknown");
        if status == 404 {
            // Already gone is the desired end state.
            return Ok(());
        }
        Err(ApiError::storage(format!("instabox delete {status} {code}")))
    }

    pub async fn instance_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        id: &str,
    ) -> Result<Instance, ApiError> {
        let out = call(
            transport,
            creds,
            "GET",
            &format!("/v1/machines/{id}"),
            None,
            None,
        )
        .await?;
        Ok(InstaBox::instance_from(
            out.get("machine").cloned().unwrap_or(out),
        ))
    }
}

#[async_trait]
impl NodeProvider for InstaBox {
    fn name(&self) -> &'static str {
        "instabox"
    }

    fn is_microvm(&self) -> bool {
        true
    }

    async fn create(
        &self,
        creds: &ProviderCredentials,
        _template: &str,
        name: &str,
    ) -> Result<Instance, ApiError> {
        // Placeholder transport so the trait can be implemented without a
        // runtime; handlers call the `*_with` helpers with a real transport.
        Err(ApiError::storage(format!(
            "instabox requires a transport: create_with({}, {})",
            creds.api_key.len(),
            security::redact(name)
        )))
    }

    async fn start(&self, _c: &ProviderCredentials, _id: &str) -> Result<(), ApiError> {
        Err(ApiError::storage("instabox requires a transport"))
    }

    async fn stop(&self, _c: &ProviderCredentials, _id: &str) -> Result<(), ApiError> {
        Err(ApiError::storage("instabox requires a transport"))
    }

    async fn destroy(&self, _c: &ProviderCredentials, _id: &str) -> Result<(), ApiError> {
        Err(ApiError::storage("instabox requires a transport"))
    }

    async fn instance(
        &self,
        _c: &ProviderCredentials,
        _id: &str,
    ) -> Result<Instance, ApiError> {
        Err(ApiError::storage("instabox requires a transport"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_documented_states() {
        let one = |v: Value| InstaBox::state_from(&v);
        assert_eq!(one(json!({"status": "running"})), InstanceState::Running);
        assert_eq!(one(json!({"status": "creating"})), InstanceState::Creating);
        assert_eq!(one(json!({"status": "suspended"})), InstanceState::Stopped);
        assert_eq!(one(json!({"status": "failed"})), InstanceState::Failed);
        assert_eq!(one(json!({"state": "ready"})), InstanceState::Running);
    }

    #[test]
    fn idempotency_is_deterministic() {
        assert_eq!(
            InstaBox::idempotency_key("create", "edge-1"),
            InstaBox::idempotency_key("create", "edge-1")
        );
        assert_ne!(
            InstaBox::idempotency_key("create", "edge-1"),
            InstaBox::idempotency_key("create", "edge-2")
        );
    }
}
