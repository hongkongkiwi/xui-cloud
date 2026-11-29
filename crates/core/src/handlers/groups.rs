//! Client groups: a logical bucket that can hold clients and hosts.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::ClientGroup;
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
        ("groups", "GET") => {
            let groups = ctx.store.groups(t).await?;
            serde_json::to_value(groups).map_err(ApiError::from)
        }
        ("groups/create", "POST") => {
            let name = text(&b, "name");
            if name.is_empty() {
                return Err(ApiError::bad_request("name is required"));
            }
            if ctx.store.groups(t).await?.iter().any(|g| g.name == name) {
                return Err(ApiError::Conflict(format!("group {name} already exists")));
            }
            let id = ctx
                .store
                .group_create(&ClientGroup {
                    id: 0,
                    tenant_id: t,
                    name,
                    remark: text(&b, "remark"),
                })
                .await?;
            Ok(json!({ "id": id, "__msg": "group created" }))
        }
        ("groups/rename", "POST") => {
            let from = text(&b, "from");
            let to = text(&b, "to");
            if from.is_empty() || to.is_empty() {
                return Err(ApiError::bad_request("`from` and `to` are required"));
            }
            let group = ctx
                .store
                .groups(t)
                .await?
                .into_iter()
                .find(|g| g.name == from)
                .ok_or(ApiError::NotFound)?;
            if ctx.store.groups(t).await?.iter().any(|g| g.name == to) {
                return Err(ApiError::Conflict(format!("group {to} already exists")));
            }
            let mut renamed = group;
            renamed.name = to;
            ctx.store.group_update(&renamed).await?;
            Ok(json!({ "__msg": "group renamed" }))
        }
        ("groups/delete", "POST") => {
            let name = text(&b, "name");
            let group = ctx
                .store
                .groups(t)
                .await?
                .into_iter()
                .find(|g| g.name == name)
                .ok_or(ApiError::NotFound)?;
            ctx.store.group_delete(group.id).await?;
            Ok(json!({ "__msg": "group deleted" }))
        }
        (r, "GET") if r.starts_with("groups/") && r.ends_with("/emails") => {
            let name = segment(r, "groups/", "/emails");
            ensure_group(ctx, t, &name).await?;
            let (clients, _) = ctx.store.clients(t, "", 0, 500).await?;
            let emails: Vec<String> = clients
                .into_iter()
                .filter(|c| c.group.as_deref() == Some(name.as_str()))
                .map(|c| c.email)
                .collect();
            serde_json::to_value(emails).map_err(ApiError::from)
        }
        (r, "POST") if r.starts_with("groups/") && r.ends_with("/hosts") => {
            let name = segment(r, "groups/", "/hosts");
            ensure_group(ctx, t, &name).await?;
            let hosts: Vec<_> = ctx
                .store
                .hosts(t)
                .await?
                .into_iter()
                .filter(|h| h.tags.iter().any(|tag| tag == &name))
                .collect();
            serde_json::to_value(hosts).map_err(ApiError::from)
        }
        ("groups/bulkAdd", "POST") => {
            let name = text(&b, "name");
            ensure_group(ctx, t, &name).await?;
            let mut moved = 0;
            for email in emails_of(&b)? {
                if let Some(mut c) = ctx.store.client(t, &email).await? {
                    c.group = Some(name.clone());
                    ctx.store.client_update(t, &c).await?;
                    moved += 1;
                }
            }
            Ok(json!({ "moved": moved, "__msg": "clients added to group" }))
        }
        ("groups/bulkRemove", "POST") => {
            let name = text(&b, "name");
            ensure_group(ctx, t, &name).await?;
            let mut moved = 0;
            for email in emails_of(&b)? {
                if let Some(mut c) = ctx.store.client(t, &email).await? {
                    if c.group.as_deref() == Some(name.as_str()) {
                        c.group = None;
                        ctx.store.client_update(t, &c).await?;
                        moved += 1;
                    }
                }
            }
            Ok(json!({ "moved": moved, "__msg": "clients removed from group" }))
        }
        ("groups/resetTraffic", "POST") => {
            let name = text(&b, "name");
            ensure_group(ctx, t, &name).await?;
            let (clients, _) = ctx.store.clients(t, "", 0, 500).await?;
            let mut reset = 0;
            for c in clients
                .iter()
                .filter(|c| c.group.as_deref() == Some(name.as_str()))
            {
                ctx.store.client_traffic_reset(t, &c.email).await?;
                reset += 1;
            }
            Ok(json!({ "reset": reset, "__msg": "group traffic reset" }))
        }
        _ => Err(ApiError::NotFound),
    }
}

/// Extract the name between two fixed route affixes.
fn segment(route: &str, prefix: &str, suffix: &str) -> String {
    route
        .trim_start_matches(prefix)
        .trim_end_matches(suffix)
        .trim_end_matches('/')
        .to_string()
}

async fn ensure_group<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    tenant_id: i64,
    name: &str,
) -> Result<(), ApiError> {
    if ctx
        .store
        .groups(tenant_id)
        .await?
        .iter()
        .any(|g| g.name == name)
    {
        Ok(())
    } else {
        Err(ApiError::NotFound)
    }
}

fn text(b: &Value, k: &str) -> String {
    b.get(k)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn emails_of(b: &Value) -> Result<Vec<String>, ApiError> {
    b.get("emails")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .ok_or_else(|| ApiError::bad_request("`emails` must be an array of strings"))
}
