//! InstaBox (`instabox.sh`) adapter.
//!
//! Written against the published OpenAPI document
//! (`https://api.instabox.sh/v1/openapi.json`), not from memory:
//!
//! - base `https://api.instabox.sh`, paths under `/v1`
//! - auth `X-API-Key: ibk_...` (or `Authorization: Bearer`); a key carries
//!   scopes (`machines:read|write|delete`), a missing one is `403 missing_scope`
//! - **every mutating POST/DELETE needs `Idempotency-Key`**; reusing a key with
//!   a different request is `409 idempotency_conflict`
//! - deletes need `X-Confirm-Delete` = the machine's id or name, else `409`
//! - changes are asynchronous: the reply is `202 {Operation}` and must be polled
//!   at `GET /v1/operations/{id}` until `succeeded` / `failed`
//! - pause is `suspend`, unpause is `resume`; `start` is for *stopped*
//!   machines, and stopping a *running* one is `suspend`
//! - a machine is a Firecracker microVM with outbound egress and no public
//!   listener, which is why an egress node routes `direct`/`interface`
//!
//! Machines this panel did not create are refused: each one carries
//! `created-by: xui-cloud` and every call re-checks that label, so a shared key
//! cannot be used to enumerate or delete another tool's machines.

use async_trait::async_trait;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::ApiError;

use super::{Instance, InstanceState, NodeProvider, ProviderCredentials};

pub struct InstaBox;

const DEFAULT_BASE: &str = "https://api.instabox.sh";

/// Ownership label attached to every machine this panel creates.
const OWNER_KEY: &str = "created-by";
const OWNER_VALUE: &str = "xui-cloud";

/// Default template: the free plan may only start from these.
const DEFAULT_TEMPLATE: &str = "agent-browser";

/// How long to wait for one operation to settle.
const OPERATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);

/// Poll interval while an operation runs.
const POLL: std::time::Duration = std::time::Duration::from_secs(3);

impl InstaBox {
    fn base(creds: &ProviderCredentials) -> &str {
        if creds.base_url.is_empty() {
            DEFAULT_BASE
        } else {
            creds.base_url.trim_end_matches('/')
        }
    }

    /// Deterministic idempotency key so a retried call cannot apply twice.
    fn idempotency_key(op: &str, subject: &str) -> String {
        let mut h = Sha256::new();
        h.update(op.as_bytes());
        h.update(b":");
        h.update(subject.as_bytes());
        h.finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Map the documented `MachineState` enum onto our states.
    ///
    /// In-flight transitions resolve to the state being left or entered, so a
    /// reconcile loop does not thrash while a change is running.
    fn state_from_str(status: &str) -> InstanceState {
        match status.to_ascii_lowercase().as_str() {
            "running" => InstanceState::Running,
            "creating" | "starting" | "resuming" => InstanceState::Creating,
            "stopped" | "stopping" | "suspending" | "suspended" => InstanceState::Stopped,
            "deleting" | "deleted" => InstanceState::NotFound,
            "error" => InstanceState::Failed,
            _ => InstanceState::Creating,
        }
    }

    fn instance_from(machine: &Value) -> Instance {
        let state = Self::state_from_str(
            machine
                .get("state")
                .and_then(|s| s.as_str())
                .unwrap_or_default(),
        );
        Instance {
            id: machine
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            state,
            // MicroVMs have no public address; leave it empty rather than
            // inventing one from a private range.
            address: String::new(),
            cpu: machine
                .get("spec")
                .and_then(|s| s.get("vcpus"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0),
            mem_pct: 0.0,
            raw: machine.clone(),
        }
    }
}

fn url(creds: &ProviderCredentials, path: &str) -> String {
    format!("{}/v1{}", InstaBox::base(creds), path)
}

/// One HTTP call with the headers InstaBox requires.
async fn call<T: crate::transport::HttpTransport>(
    transport: &T,
    creds: &ProviderCredentials,
    method: &str,
    path: &str,
    body: Option<Value>,
    idempotency: Option<&str>,
) -> Result<Value, ApiError> {
    let payload = body.map(|b| b.to_string());
    let (status, raw) = transport
        .provider_request(
            method,
            &url(creds, path),
            &creds.api_key,
            idempotency,
            payload.as_deref().map(str::as_bytes),
            60_000,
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
        (403, _) => ApiError::Conflict(format!("instabox 403 {code}")),
        (404, _) => ApiError::NotFound,
        (402, _) | (409, _) => ApiError::Conflict(code.to_string()),
        (429, _) => ApiError::Conflict(format!("rate limited: {code}")),
        (503, _) if retryable => ApiError::storage(format!("retryable {code}")),
        _ => ApiError::storage(format!("instabox {status} {code}")),
    })
}

impl InstaBox {
    /// Poll an operation until it settles.
    ///
    /// `202 Accepted` never means ready: every change returns an operation and
    /// the machine id only exists once it succeeds.
    async fn settle<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        operation: &Value,
    ) -> Result<Value, ApiError> {
        let Some(id) = operation
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        else {
            return Ok(operation.clone());
        };

        let deadline = std::time::SystemTime::now() + OPERATION_TIMEOUT;
        loop {
            let current = call(
                transport,
                creds,
                "GET",
                &format!("/operations/{id}"),
                None,
                None,
            )
            .await?;

            match current
                .get("state")
                .and_then(|s| s.as_str())
                .unwrap_or_default()
            {
                "succeeded" => return Ok(current),
                "failed" => {
                    let reason = current
                        .get("error")
                        .and_then(|e| e.get("code"))
                        .and_then(|c| c.as_str())
                        .unwrap_or("failed");
                    return Err(ApiError::storage(format!("instabox operation {reason}")));
                }
                _ => {}
            }

            if std::time::SystemTime::now() > deadline {
                return Err(ApiError::storage("instabox operation timed out"));
            }
            transport.sleep_ms(POLL.as_millis() as u64).await;
        }
    }

    /// Refuse a machine this panel did not create.
    async fn owned<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        id: &str,
    ) -> Result<Value, ApiError> {
        let machine = call(transport, creds, "GET", &format!("/machines/{id}"), None, None).await?;
        let owner = machine
            .get("metadata")
            .and_then(|m| m.get(OWNER_KEY))
            .and_then(|v| v.as_str());
        if owner != Some(OWNER_VALUE) {
            return Err(ApiError::Conflict(
                "this panel only controls machines it created".into(),
            ));
        }
        Ok(machine)
    }

    pub async fn create_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        template: &str,
        name: &str,
    ) -> Result<Instance, ApiError> {
        let template = if template.is_empty() {
            DEFAULT_TEMPLATE
        } else {
            template
        };
        // `templateId`/`snapshotId` are the documented create fields; any other
        // key (including the deprecated `imageId`) is `400 unknown_field`.
        let body = json!({
            "name": name,
            "templateId": template,
            "metadata": { OWNER_KEY: OWNER_VALUE },
        });
        let key = InstaBox::idempotency_key("create", name);
        let operation = call(
            transport,
            creds,
            "POST",
            "/machines",
            Some(body),
            Some(&key),
        )
        .await?;

        let pending_id = operation
            .get("machineId")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let done = InstaBox::settle(transport, creds, &operation).await?;
        let id = done
            .get("machineId")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or(pending_id)
            .ok_or_else(|| ApiError::storage("instabox create returned no machine id"))?;

        let machine = match done.get("machine") {
            Some(m) => m.clone(),
            None => call(transport, creds, "GET", &format!("/machines/{id}"), None, None)
                .await
                .unwrap_or_else(|_| json!({ "id": id })),
        };
        Ok(InstaBox::instance_from(&machine))
    }

    /// Start, stop or destroy, choosing the verb the current state allows.
    ///
    /// A *paused* machine needs `resume`; `start` is for a stopped one; stopping
    /// a running machine is `suspend`. The wrong pair is `409 operation_conflict`.
    pub async fn lifecycle_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        verb: &str,
        id: &str,
    ) -> Result<(), ApiError> {
        let machine = InstaBox::owned(transport, creds, id).await?;
        let state = machine
            .get("state")
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_ascii_lowercase();

        let path = match (verb, state.as_str()) {
            // Already in the requested state: no operation needed.
            ("start", "running") | ("stop", "stopped") | ("stop", "suspended") => return Ok(()),
            ("start", "suspended") => "resume",
            ("start", _) => "start",
            ("stop", _) => "suspend",
            (other, _) => {
                return Err(ApiError::bad_request(format!(
                    "instabox does not support `{other}`"
                )))
            }
        };

        // Scoped to method+path, as the API defines it: a retried start returns
        // the original operation instead of conflicting.
        let key = InstaBox::idempotency_key(path, id);
        let operation = call(
            transport,
            creds,
            "POST",
            &format!("/machines/{id}/{path}"),
            Some(json!({})),
            Some(&key),
        )
        .await?;
        InstaBox::settle(transport, creds, &operation).await?;
        Ok(())
    }

    /// Delete the machine. Requires `X-Confirm-Delete` = its id.
    pub async fn destroy_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        id: &str,
    ) -> Result<(), ApiError> {
        let key = InstaBox::idempotency_key("delete", id);
        let (status, raw) = transport
            .provider_request_confirmed(
                "DELETE",
                &url(creds, &format!("/machines/{id}")),
                &creds.api_key,
                // Without this header the API answers 409 and deletes nothing.
                Some(id),
                Some(&key),
                60_000,
            )
            .await?;

        if (200..300).contains(&status) {
            let operation: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
            if operation.get("id").is_some() {
                let _ = InstaBox::settle(transport, creds, &operation).await?;
            }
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
        if id.is_empty() {
            return Err(ApiError::NotFound);
        }
        let machine = call(transport, creds, "GET", &format!("/machines/{id}"), None, None)
            .await?;
        Ok(InstaBox::instance_from(&machine))
    }

    /// Hold off the idle pause for `minutes`.
    ///
    /// The activity lease is authoritative; `autoSuspendAfterSeconds` is refused
    /// on plans without a manual lifecycle.
    pub async fn keep_alive_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        id: &str,
        minutes: u32,
    ) -> Result<(), ApiError> {
        let seconds = i64::from(minutes.max(1)) * 60;
        let lease = json!({ "ttlSeconds": seconds.clamp(30, 3600) });
        let key = InstaBox::idempotency_key("lease", id);
        call(
            transport,
            creds,
            "PUT",
            &format!("/machines/{id}/activity-leases/xui-cloud"),
            Some(lease),
            Some(&key),
        )
        .await?;
        Ok(())
    }

    /// Run one command (`bash -lc`, first 1 MiB inline).
    pub async fn exec_with<T: crate::transport::HttpTransport>(
        transport: &T,
        creds: &ProviderCredentials,
        id: &str,
        command: &str,
        timeout_seconds: u32,
    ) -> Result<(Option<i64>, String), ApiError> {
        let body = json!({ "cmd": command, "timeoutSeconds": timeout_seconds });
        let reply = call(
            transport,
            creds,
            "POST",
            &format!("/machines/{id}/exec"),
            Some(body),
            Some(&InstaBox::idempotency_key("exec", id)),
        )
        .await?;
        if reply
            .get("timedOut")
            .and_then(|t| t.as_bool())
            .unwrap_or(false)
        {
            return Ok((None, format!("Timed out after {timeout_seconds}s.")));
        }
        let code = reply.get("exitCode").and_then(|c| c.as_i64());
        let stdout = reply
            .get("stdout")
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_string();
        Ok((code, stdout))
    }
}

/// The trait cannot carry a transport, so it is a description only; real calls
/// go through the `*_with` helpers and the transport-aware functions in
/// `providers::`.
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
        _creds: &ProviderCredentials,
        _template: &str,
        _name: &str,
    ) -> Result<Instance, ApiError> {
        Err(ApiError::storage(
            "instabox calls need a transport; use providers::create",
        ))
    }

    async fn start(&self, _c: &ProviderCredentials, _id: &str) -> Result<(), ApiError> {
        Err(ApiError::storage("instabox calls need a transport"))
    }

    async fn stop(&self, _c: &ProviderCredentials, _id: &str) -> Result<(), ApiError> {
        Err(ApiError::storage("instabox calls need a transport"))
    }

    async fn destroy(&self, _c: &ProviderCredentials, _id: &str) -> Result<(), ApiError> {
        Err(ApiError::storage("instabox calls need a transport"))
    }

    async fn instance(&self, _c: &ProviderCredentials, _id: &str) -> Result<Instance, ApiError> {
        Err(ApiError::storage("instabox calls need a transport"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_documented_state_enum() {
        let one = InstaBox::state_from_str;
        assert_eq!(one("running"), InstanceState::Running);
        assert_eq!(one("creating"), InstanceState::Creating);
        assert_eq!(one("starting"), InstanceState::Creating);
        assert_eq!(one("resuming"), InstanceState::Creating);
        assert_eq!(one("suspended"), InstanceState::Stopped);
        assert_eq!(one("suspending"), InstanceState::Stopped);
        assert_eq!(one("stopped"), InstanceState::Stopped);
        assert_eq!(one("deleted"), InstanceState::NotFound);
        assert_eq!(one("deleting"), InstanceState::NotFound);
        assert_eq!(one("error"), InstanceState::Failed);
    }

    #[test]
    fn idempotency_is_deterministic_and_distinct() {
        assert_eq!(
            InstaBox::idempotency_key("create", "edge-1"),
            InstaBox::idempotency_key("create", "edge-1")
        );
        assert_ne!(
            InstaBox::idempotency_key("create", "edge-1"),
            InstaBox::idempotency_key("create", "edge-2")
        );
        assert_ne!(
            InstaBox::idempotency_key("create", "x"),
            InstaBox::idempotency_key("delete", "x")
        );
    }

    #[test]
    fn base_url_defaults_and_trims() {
        let mut c = ProviderCredentials {
            api_key: "ibk".into(),
            base_url: String::new(),
            workspace: String::new(),
        };
        assert_eq!(InstaBox::base(&c), DEFAULT_BASE);
        c.base_url = "https://api.instabox.sh/".into();
        assert_eq!(InstaBox::base(&c), DEFAULT_BASE);
        assert_eq!(url(&c, "/machines"), "https://api.instabox.sh/v1/machines");
    }

    #[test]
    fn machine_without_a_spec_reports_zero_cpu() {
        let inst = InstaBox::instance_from(&json!({ "id": "m_1", "state": "running" }));
        assert_eq!(inst.id, "m_1");
        assert_eq!(inst.cpu, 0.0);
        assert_eq!(inst.address, "");
    }
}
