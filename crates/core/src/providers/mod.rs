//! Provider abstraction for on-demand nodes.
//!
//! A *provider* turns budget into a machine that can run an Xray node. The
//! panel only needs four verbs from it, so a new provider is one small struct:
//!
//! - `create`  — provision a machine, return its provider-side id
//! - `start` / `stop` — running vs not running (stop must release the bill)
//! - `destroy` — delete it
//! - `state`   — what the provider currently thinks
//!
//! Providers are intentionally **not** modelled as "VPS with a public IP".
//! MicroVM providers (InstaBox, E2B, Modal) give a machine outbound egress and
//! a private address; that is exactly what an egress node needs, and it is why
//! routing rules target `direct`/`interface` rather than a public listener.

use async_trait::async_trait;
use serde_json::Value;

use crate::error::ApiError;

/// A machine as a provider reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceState {
    Creating,
    Running,
    Stopped,
    Paused,
    Failed,
    NotFound,
}

impl InstanceState {
    /// Whether this state bills compute and could carry traffic.
    pub fn is_running(self) -> bool {
        matches!(self, InstanceState::Running)
    }

    /// Whether the provisioner holds resources for it.
    pub fn exists(self) -> bool {
        !matches!(self, InstanceState::NotFound | InstanceState::Failed)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            InstanceState::Creating => "creating",
            InstanceState::Running => "running",
            InstanceState::Stopped => "stopped",
            InstanceState::Paused => "paused",
            InstanceState::Failed => "failed",
            InstanceState::NotFound => "missing",
        }
    }
}

/// A provider-side machine description.
#[derive(Debug, Clone)]
pub struct Instance {
    pub id: String,
    pub state: InstanceState,
    /// Public address, when the provider gives one (usually empty for microVMs).
    pub address: String,
    pub cpu: f64,
    pub mem_pct: f64,
    /// Everything else the provider returned, kept for diagnostics.
    pub raw: Value,
}

/// Credentials for one provider, per tenant.
#[derive(Debug, Clone)]
pub struct ProviderCredentials {
    pub api_key: String,
    pub base_url: String,
    /// Provider workspace/org to create inside, when supported.
    pub workspace: String,
}

#[async_trait]
pub trait NodeProvider: Send + Sync {
    /// Stable provider id, matching `node_provisions.provider`.
    fn name(&self) -> &'static str;

    /// Providers whose machines are microVMs reach the network only outbound.
    fn is_microvm(&self) -> bool {
        false
    }

    async fn create(
        &self,
        creds: &ProviderCredentials,
        template: &str,
        name: &str,
    ) -> Result<Instance, ApiError>;

    async fn start(&self, creds: &ProviderCredentials, id: &str) -> Result<(), ApiError>;
    async fn stop(&self, creds: &ProviderCredentials, id: &str) -> Result<(), ApiError>;
    async fn destroy(&self, creds: &ProviderCredentials, id: &str) -> Result<(), ApiError>;
    async fn instance(&self, creds: &ProviderCredentials, id: &str) -> Result<Instance, ApiError>;
}

/// Transport-aware provider calls.
///
/// The `NodeProvider` trait cannot carry a transport (it is resolved as
/// `&dyn`), so every real call goes through these free functions. The trait
/// remains the description of what a provider is; these are how it is driven.
pub async fn create<T: crate::transport::HttpTransport>(
    transport: &T,
    name: &str,
    creds: &ProviderCredentials,
    template: &str,
    label: &str,
) -> Result<Instance, ApiError> {
    match name {
        "instabox" => instabox::InstaBox::create_with(transport, creds, template, label).await,
        other => Err(ApiError::bad_request(format!("unknown provider `{other}`"))),
    }
}

pub async fn lifecycle<T: crate::transport::HttpTransport>(
    transport: &T,
    name: &str,
    creds: &ProviderCredentials,
    verb: &str,
    id: &str,
) -> Result<(), ApiError> {
    match name {
        "instabox" => instabox::InstaBox::lifecycle_with(transport, creds, verb, id).await,
        other => Err(ApiError::bad_request(format!("unknown provider `{other}`"))),
    }
}

pub async fn destroy<T: crate::transport::HttpTransport>(
    transport: &T,
    name: &str,
    creds: &ProviderCredentials,
    id: &str,
) -> Result<(), ApiError> {
    match name {
        "instabox" => instabox::InstaBox::destroy_with(transport, creds, id).await,
        other => Err(ApiError::bad_request(format!("unknown provider `{other}`"))),
    }
}

pub async fn keep_alive<T: crate::transport::HttpTransport>(
    transport: &T,
    name: &str,
    creds: &ProviderCredentials,
    id: &str,
    minutes: u32,
) -> Result<(), ApiError> {
    match name {
        "instabox" => instabox::InstaBox::keep_alive_with(transport, creds, id, minutes).await,
        other => Err(ApiError::bad_request(format!("unknown provider `{other}`"))),
    }
}

pub async fn exec<T: crate::transport::HttpTransport>(
    transport: &T,
    name: &str,
    creds: &ProviderCredentials,
    id: &str,
    command: &str,
    timeout_seconds: u32,
) -> Result<(Option<i64>, String), ApiError> {
    match name {
        "instabox" => {
            instabox::InstaBox::exec_with(transport, creds, id, command, timeout_seconds).await
        }
        other => Err(ApiError::bad_request(format!("unknown provider `{other}`"))),
    }
}

pub async fn state<T: crate::transport::HttpTransport>(
    transport: &T,
    name: &str,
    creds: &ProviderCredentials,
    id: &str,
) -> InstanceState {
    if id.is_empty() {
        return InstanceState::NotFound;
    }
    match name {
        "instabox" => instabox::InstaBox::instance_with(transport, creds, id)
            .await
            .map(|i| i.state)
            .unwrap_or(InstanceState::NotFound),
        _ => InstanceState::NotFound,
    }
}

/// Resolve a provider by name.
pub fn provider_by_name(name: &str) -> Option<&'static dyn NodeProvider> {
    match name {
        "instabox" => Some(&instabox::InstaBox),
        _ => None,
    }
}

/// Providers this build can drive.
pub fn known_providers() -> Vec<&'static str> {
    vec!["instabox"]
}

pub mod instabox;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_semantics() {
        assert!(InstanceState::Running.is_running());
        assert!(!InstanceState::Paused.is_running());
        assert!(!InstanceState::NotFound.exists());
        assert!(!InstanceState::Failed.exists());
        assert!(InstanceState::Stopped.exists());
    }

    #[test]
    fn resolve_provider() {
        assert!(provider_by_name("instabox").is_some());
        assert!(provider_by_name("no-such-provider").is_none());
    }
}
