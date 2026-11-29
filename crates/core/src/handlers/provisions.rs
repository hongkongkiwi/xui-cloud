//! Provisioning and dynamic-node lifecycle API.
//!
//! Customers spin nodes up and down through here; the scheduler reconciles the
//! ones marked dynamic. A node is only ever scaled on an explicit decision, and
//! each transition records its reason so a bill can be explained.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::lifecycle;
use crate::models::{Node, NodeMode, NodeProvision};
use crate::providers;
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    body: Option<&Value>,
) -> Result<Value, ApiError> {
    let t = ctx.tenant_id;
    let b = body.cloned().unwrap_or(Value::Null);

    match (route, method) {
        // --------------------------------------------------- provider catalogue
        ("providers", "GET") => Ok(json!({
            "providers": providers::known_providers().iter().map(|p| json!({
                "name": p,
                "microvm": providers::provider_by_name(p).map(|x| x.is_microvm()).unwrap_or(false),
            })).collect::<Vec<_>>()
        })),

        // ------------------------------------------------------- provisions
        ("provisions", "GET") => {
            let list = ctx.store.provisions(t).await?;
            serde_json::to_value(list).map_err(ApiError::from)
        }
        // Spin up now, regardless of the idle window.
        (r, "POST") if r.starts_with("provisions/") && r.ends_with("/up") => {
            let node_id = segment(r, "provisions/", "/up")?;
            let provision = ctx.store.provision_for(t, node_id).await?.ok_or(ApiError::NotFound)?;
            let provider = providers::provider_by_name(&provision.provider)
                .ok_or_else(|| ApiError::bad_request("unknown provider"))?;
            let creds = lifecycle::credentials_for(t, &provision.provider);
            let state = providers::state(
                ctx.transport,
                &provision.provider,
                &creds,
                &provision.instance_id,
            )
            .await;

            let (action, reason, instance_id) = lifecycle::reconcile(
                ctx.transport,
                &provision,
                provider,
                &creds,
                state,
                true,
                crate::auth::now_secs(),
            )
            .await?;
            // Persist the provider's instance id, otherwise a later stop has
            // no handle and silently does nothing.
            let instance = instance_id.unwrap_or_else(|| provision.instance_id.clone());
            ctx.store
                .provision_patch(
                    t,
                    node_id,
                    if action == lifecycle::Action::Hold {
                        &provision.state
                    } else {
                        "running"
                    },
                    &instance,
                    crate::auth::now_secs(),
                    crate::auth::now_secs(),
                    provision.spent_cents,
                    "",
                )
                .await?;
            Ok(json!({ "action": format!("{action:?}"), "reason": reason.as_str(), "__msg": "node up" }))
        }

        // Release now.
        (r, "POST") if r.starts_with("provisions/") && r.ends_with("/down") => {
            let node_id = segment(r, "provisions/", "/down")?;
            let provision = ctx.store.provision_for(t, node_id).await?.ok_or(ApiError::NotFound)?;
            if provision.instance_id.is_empty() {
                return Ok(json!({ "__msg": "nothing to release" }));
            }
            let creds = lifecycle::credentials_for(t, &provision.provider);
            providers::lifecycle(ctx.transport, &provision.provider, &creds, "stop", &provision.instance_id)
                .await?;
            ctx.store
                .provision_patch(
                    t,
                    node_id,
                    "stopped",
                    &provision.instance_id,
                    provision.last_active,
                    provision.last_scale,
                    provision.spent_cents,
                    "",
                )
                .await?;

            // A microVM node that is released can no longer carry traffic.
            if let Some(node) = ctx.store.node(node_id).await? {
                if node.tenant_id == t {
                    let _ = ctx.store.node_mark_offline(node_id, "released").await?;
                }
            }
            Ok(json!({ "__msg": "node released" }))
        }

        // Destroy the machine entirely.
        (r, "DELETE") if r.starts_with("provisions/") => {
            let node_id = r["provisions/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let Some(provision) = ctx.store.provision_for(t, node_id).await? else {
                return Err(ApiError::NotFound);
            };
            if !provision.instance_id.is_empty() {
                let creds = lifecycle::credentials_for(t, &provision.provider);
                providers::destroy(ctx.transport, &provision.provider, &creds, &provision.instance_id)
                    .await?;
            }
            ctx.store
                .provision_patch(t, node_id, "destroyed", "", 0, 0, provision.spent_cents, "")
                .await?;
            Ok(json!({ "__msg": "machine destroyed" }))
        }

        // Mark active: called by the panel when a client connects.
        (r, "POST") if r.starts_with("provisions/") && r.ends_with("/touch") => {
            let node_id = segment(r, "provisions/", "/touch")?;
            let provision = ctx.store.provision_for(t, node_id).await?.ok_or(ApiError::NotFound)?;
            ctx.store
                .provision_patch(
                    t,
                    node_id,
                    if provision.state.is_empty() { "running" } else { &provision.state },
                    &provision.instance_id,
                    crate::auth::now_secs(),
                    provision.last_scale,
                    provision.spent_cents,
                    "",
                )
                .await?;
            Ok(json!({ "__msg": "activity recorded" }))
        }

        // Create (or update) the provision attached to a node.
        (r, "POST") if r.starts_with("provisions/") => {
            let node_id = r["provisions/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let node = ctx.store.node(node_id).await?.ok_or(ApiError::NotFound)?;
            if node.tenant_id != t {
                return Err(ApiError::NotFound);
            }

            let provider = b
                .get("provider")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if providers::provider_by_name(provider).is_none() {
                return Err(ApiError::bad_request(format!(
                    "unknown provider `{provider}`; known: {}",
                    providers::known_providers().join(", ")
                )));
            }

            let mode = NodeMode::parse(
                b.get("mode").and_then(|v| v.as_str()).unwrap_or("static"),
            );
            let now = crate::auth::now_secs();
            let provision = NodeProvision {
                id: 0,
                tenant_id: t,
                node_id: Some(node_id),
                provider: provider.to_string(),
                mode: mode.as_str().to_string(),
                template: b
                    .get("template")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                region: b
                    .get("region")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                instance_id: b
                    .get("instanceId")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                state: "idle".into(),
                last_active: now,
                last_scale: 0,
                idle_seconds: b
                    .get("idleSeconds")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(600),
                max_runtime_seconds: b
                    .get("maxRuntimeSeconds")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                monthly_budget_cents: b
                    .get("monthlyBudgetCents")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                spent_cents: 0,
                last_error: String::new(),
                created_at: now,
                updated_at: now,
            };
            let id = ctx.store.provision_put(&provision).await?;
            Ok(json!({ "id": id, "mode": mode.as_str(), "__msg": "provision saved" }))
        }

        // Generic read last, so `provisions/:id/up` and friends match first.
        (r, "GET") if r.starts_with("provisions/") => {
            let node_id = r["provisions/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            match ctx.store.provision_for(t, node_id).await? {
                Some(p) => serde_json::to_value(p).map_err(ApiError::from),
                None => Ok(Value::Null),
            }
        }

        _ => Err(ApiError::NotFound),
    }
}

fn segment(route: &str, prefix: &str, suffix: &str) -> Result<i64, ApiError> {
    route
        .trim_start_matches(prefix)
        .trim_end_matches(suffix)
        .trim_end_matches('/')
        .parse()
        .map_err(|_| ApiError::NotFound)
}

/// Reconcile every dynamic provision. Called by the scheduled handler.
pub async fn reconcile_all<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
) -> Result<Vec<(i64, String)>, ApiError> {
    let due = ctx.store.dynamic_provisions_due().await?;
    let mut out = Vec::new();
    let now = crate::auth::now_secs();

    for provision in due {
        let Some(provider) = providers::provider_by_name(&provision.provider) else {
            continue;
        };
        let creds = lifecycle::credentials_for(provision.tenant_id, &provision.provider);
        // Ask the provider through a real transport. The trait's `instance` is
        // a placeholder and always reports "missing", which would make the
        // scheduler recreate forever and never observe an idle window.
        let state = crate::providers::state(
            ctx.transport,
            &provision.provider,
            &creds,
            &provision.instance_id,
        )
        .await;

        match lifecycle::reconcile(ctx.transport, &provision, provider, &creds, state, true, now)
            .await
        {
            Ok((action, reason, instance_id)) => {
                if action != lifecycle::Action::Hold {
                    let instance =
                        instance_id.unwrap_or_else(|| provision.instance_id.clone());
                    if let Err(e) = ctx
                        .store
                        .provision_patch(
                            provision.tenant_id,
                            provision.node_id.unwrap_or(0),
                            if action == lifecycle::Action::Stop {
                                "stopped"
                            } else {
                                "running"
                            },
                            &instance,
                            provision.last_active,
                            now,
                            provision.spent_cents,
                            "",
                        )
                        .await
                    {
                        crate::log_warn(&format!(
                            "lifecycle patch failed node={}: {e}",
                            provision.node_id.unwrap_or(0)
                        ));
                    }
                }
                out.push((provision.node_id.unwrap_or(0), reason.as_str().to_string()));
            }
            Err(e) => {
                // A release that the provider refused must not leave the row
                // claiming to bill. Mark it stopped with the provider's reason,
                // so an operator sees the disagreement instead of a silent
                // "running" node that no longer exists.
                let (state, instance): (String, String) = if is_stop(&e) {
                    ("stopped".to_string(), provision.instance_id.clone())
                } else {
                    (provision.state.clone(), provision.instance_id.clone())
                };
                if let Err(pe) = ctx
                    .store
                    .provision_patch(
                        provision.tenant_id,
                        provision.node_id.unwrap_or(0),
                        &state,
                        &instance,
                        provision.last_active,
                        provision.last_scale,
                        provision.spent_cents,
                        &e.to_string(),
                    )
                    .await
                {
                    crate::log_warn(&format!("lifecycle patch failed: {pe}"));
                }
                out.push((provision.node_id.unwrap_or(0), format!("error: {e}")));
            }
        }
    }
    Ok(out)
}

/// Whether a provider error came from a release attempt.
fn is_stop(e: &ApiError) -> bool {
    matches!(e, ApiError::NotFound)
}

/// Keep the node row's mode in sync with its provision.
pub fn is_dynamic(provision: Option<&NodeProvision>) -> bool {
    provision
        .map(|p| p.mode.eq_ignore_ascii_case("dynamic"))
        .unwrap_or(false)
}

/// Unused-import guard for the Node type used in signatures above.
#[allow(dead_code)]
fn _typing(_: Node) {}
