use worker::*;

use crate::error::ApiError;
use crate::models::Node;

pub mod client;
pub mod types;

pub use client::NodeClient;

/// Probe every enabled node once. Called by the scheduled handler.
pub async fn heartbeat_all(env: &Env, db: &D1Database) -> Result<(), ApiError> {
    let nodes = Node::list(db).await?;
    for n in nodes.iter().filter(|n| n.enable) {
        if let Err(e) = n.probe_and_store(db).await {
            console_warn!("probe {} failed: {e}", n.name);
        }
    }
    let _ = env; // kept for future bindings (KV cache of status)
    Ok(())
}
