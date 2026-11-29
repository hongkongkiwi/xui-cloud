//! Client extras: HWIDs, WireGuard devices, observed IPs, links, bulk ops,
//! export/import and maintenance sweeps.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::handlers::billing::plan_for;
use crate::models::Client;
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
        // ---------------------------------------------------------- HWIDs
        (r, "GET") if r.starts_with("clients/hwids/") => {
            let email = decode(r["clients/hwids/".len()..].trim_end_matches('/'));
            let rows = ctx.store.hwids(t, &email).await?;
            serde_json::to_value(rows).map_err(ApiError::from)
        }
        (r, "POST") if r.starts_with("clients/hwids/") => {
            let rest = r["clients/hwids/".len()..].trim_end_matches('/');
            if let Some((email, hwid)) = rest.split_once('/') {
                if hwid.ends_with("/block") {
                    let hwid = hwid.trim_end_matches("/block");
                    let email = decode(email);
                    let blocked = b.get("blocked").and_then(|v| v.as_bool()).unwrap_or(true);
                    ctx.store.hwid_block(t, &email, hwid, blocked).await?;
                    return Ok(json!({ "__msg": "hwid updated" }));
                }
            }
            let email = decode(rest);
            let hwid = b
                .get("hwid")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("hwid is required"))?;
            ctx.store.hwid_add(t, &email, hwid).await?;
            Ok(json!({ "__msg": "hwid added" }))
        }
        (r, "DELETE") if r.starts_with("clients/hwids/") => {
            let rest = r["clients/hwids/".len()..].trim_end_matches('/');
            let (email, hwid) = match rest.split_once('/') {
                Some((e, h)) => (decode(e), h.to_string()),
                None => (decode(rest), String::new()),
            };
            if hwid.is_empty() {
                // DELETE /hwids/:email clears every hwid for the client.
                for row in ctx.store.hwids(t, &email).await? {
                    ctx.store.hwid_delete(t, &email, &row.hwid).await?;
                }
            } else {
                ctx.store.hwid_delete(t, &email, &hwid).await?;
            }
            Ok(json!({ "__msg": "hwid deleted" }))
        }

        // ------------------------------------------------ WireGuard devices
        (r, "GET") if r.starts_with("clients/wireguardDevices") => {
            let email = query(r, "email").map(|e| decode(&e)).unwrap_or_default();
            let rows = ctx.store.wireguard_devices(t, &email).await?;
            serde_json::to_value(rows).map_err(ApiError::from)
        }
        (r, "DELETE") if r.starts_with("clients/wireguardDevices/") => {
            let id = r["clients/wireguardDevices/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            ctx.store.wireguard_device_delete(t, "", id).await?;
            Ok(json!({ "__msg": "device deleted" }))
        }

        // ---------------------------------------------------------- IPs
        (r, "POST") if r.starts_with("clients/ips/") => {
            let email = decode(r["clients/ips/".len()..].trim_end_matches('/'));
            let ips = b
                .get("ips")
                .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
                .unwrap_or_default();
            let now = crate::auth::now_secs();
            for ip in ips {
                ctx.store.client_ips_put(t, &email, &ip, now).await?;
            }
            Ok(json!({ "__msg": "ips recorded" }))
        }
        (r, "POST") if r.starts_with("clients/clearIps/") => {
            let email = decode(r["clients/clearIps/".len()..].trim_end_matches('/'));
            ctx.store.client_ips_clear(t, &email).await?;
            Ok(json!({ "__msg": "ips cleared" }))
        }

        (r, "GET") if r.starts_with("clients/get/subId/") => {
            let sub_id = r["clients/get/subId/".len()..].to_string();
            match ctx.store.client_by_sub_id(t, &sub_id).await? {
                Some(c) => serde_json::to_value(c).map_err(ApiError::from),
                None => Ok(Value::Null),
            }
        }
        (r, "GET") if r.starts_with("clients/get/tgId/") => {
            let tg_id = r["clients/get/tgId/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let (clients, _) = ctx.store.clients(t, "", 0, 500).await?;
            match clients.into_iter().find(|c| c.tg_id == tg_id) {
                Some(c) => serde_json::to_value(c).map_err(ApiError::from),
                None => Ok(Value::Null),
            }
        }
        (r, "POST") if r.ends_with("/externalLinks") => {
            let email = decode(&r["clients/".len()..].trim_end_matches("/externalLinks"));
            if ctx.store.client(t, &email).await?.is_none() {
                return Err(ApiError::NotFound);
            }
            let url = b
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("url is required"))?;
            let remark = b.get("remark").and_then(|v| v.as_str()).unwrap_or_default();
            ctx.store
                .client_external_link_put(t, &email, remark, url)
                .await?;
            let links = ctx.store.client_external_links(t, &email).await?;
            serde_json::to_value(links).map_err(ApiError::from)
        }
        (r, "GET") if r.ends_with("/externalLinks") => {
            let email = decode(&r["clients/".len()..].trim_end_matches("/externalLinks"));
            let links = ctx.store.client_external_links(t, &email).await?;
            serde_json::to_value(links).map_err(ApiError::from)
        }

        // ---------------------------------------------------------- links
        (r, "GET") if r.starts_with("clients/links/") => {
            let email = decode(&r["clients/links/".len()..]);
            let client = ctx.store.client(t, &email).await?.ok_or(ApiError::NotFound)?;
            crate::handlers::sub::links_for(ctx, &client).await
        }
        (r, "GET") if r.starts_with("clients/subLinks/") => {
            let sub_id = r["clients/subLinks/".len()..].to_string();
            crate::handlers::sub::handle(ctx, &format!("sub/{sub_id}"), "GET", None).await
        }

        // ------------------------------------------------------- bulk ops
        ("clients/bulkEnable", "POST") | ("clients/bulkDisable", "POST") => {
            let enable = route.ends_with("bulkEnable");
            let emails = emails_of(&b)?;
            let mut changed = 0;
            for email in emails {
                if let Some(mut c) = ctx.store.client(t, &email).await? {
                    c.enable = enable;
                    c.updated_at = crate::auth::now_secs();
                    ctx.store.client_update(t, &c).await?;
                    changed += 1;
                }
            }
            Ok(json!({ "changed": changed, "__msg": "saved" }))
        }
        ("clients/bulkResetTraffic", "POST") => {
            let mut reset = 0;
            for email in emails_of(&b)? {
                if ctx.store.client(t, &email).await?.is_some() {
                    ctx.store.client_traffic_reset(t, &email).await?;
                    reset += 1;
                }
            }
            Ok(json!({ "reset": reset, "__msg": "traffic reset" }))
        }
        ("clients/bulkDel", "POST") => {
            let mut deleted = 0;
            for email in emails_of(&b)? {
                if ctx.store.client(t, &email).await?.is_some() {
                    ctx.store.client_delete(t, &email).await?;
                    deleted += 1;
                }
            }
            Ok(json!({ "deleted": deleted, "__msg": "clients deleted" }))
        }
        ("clients/bulkAdjust", "POST") => {
            // Add/subtract traffic and extend/shorten expiry across clients.
            let emails = emails_of(&b)?;
            let add_bytes = b.get("addBytes").and_then(|v| v.as_i64()).unwrap_or(0);
            let add_days = b.get("addDays").and_then(|v| v.as_i64()).unwrap_or(0);
            let mut adjusted = 0;
            for email in emails {
                if let Some(mut c) = ctx.store.client(t, &email).await? {
                    if add_bytes != 0 {
                        let gb = c.total_gb.saturating_add(add_bytes / (1024 * 1024 * 1024));
                        c.total_gb = gb.max(0);
                    }
                    if add_days != 0 {
                        let base = if c.expiry_time == 0 {
                            crate::auth::now_secs()
                        } else {
                            c.expiry_time
                        };
                        c.expiry_time = (base + add_days * 86_400).max(0);
                    }
                    c.updated_at = crate::auth::now_secs();
                    ctx.store.client_update(t, &c).await?;
                    adjusted += 1;
                }
            }
            Ok(json!({ "adjusted": adjusted, "__msg": "clients adjusted" }))
        }
        ("clients/bulkCreate", "POST") => {
            let rows = b
                .as_array()
                .cloned()
                .or_else(|| b.get("clients").and_then(|v| v.as_array()).cloned())
                .unwrap_or_default();
            let plan = plan_for(ctx, t).await?;
            let mut totals = ctx.store.tenant_totals(t).await?;
            let mut created = 0;
            let mut skipped = Vec::new();
            for row in rows {
                let email = row
                    .get("email")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                if email.is_empty() || ctx.store.client(t, &email).await?.is_some() {
                    skipped.push(email);
                    continue;
                }
                if crate::billing::can_add_client(&plan, totals.client).into_result().is_err() {
                    skipped.push(email);
                    continue;
                }
                let c = super::clients::client_from(&row, &email);
                ctx.store.client_create(t, &c).await?;
                totals.client += 1;
                created += 1;
            }
            Ok(json!({ "created": created, "skipped": skipped, "__msg": "clients created" }))
        }
        ("clients/bulkAttach", "POST") => {
            let emails = emails_of(&b)?;
            let inbound = b
                .get("inboundId")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| ApiError::bad_request("inboundId is required"))?;
            let mut attached = 0;
            for email in emails {
                if ctx.store.client(t, &email).await?.is_some() {
                    ctx.store.client_attach(t, &email, inbound).await?;
                    attached += 1;
                }
            }
            Ok(json!({ "attached": attached, "__msg": "clients attached" }))
        }
        ("clients/bulkDetach", "POST") => {
            let emails = emails_of(&b)?;
            let inbound = b
                .get("inboundId")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| ApiError::bad_request("inboundId is required"))?;
            let mut detached = 0;
            for email in emails {
                ctx.store.client_detach(t, &email, inbound).await?;
                detached += 1;
            }
            Ok(json!({ "detached": detached, "__msg": "clients detached" }))
        }
        (r, "GET") if r.starts_with("clients/bulkAttach/") => {
            let inbound = r["clients/bulkAttach/".len()..]
                .parse::<i64>()
                .map_err(|_| ApiError::NotFound)?;
            let (clients, _) = ctx.store.clients(t, "", 0, 500).await?;
            let attached: Vec<_> = clients
                .into_iter()
                .filter(|c| c.enable)
                .map(|c| json!({ "email": c.email, "inboundId": inbound }))
                .collect();
            serde_json::to_value(attached).map_err(ApiError::from)
        }
        ("clients/activeInbounds", "POST") | ("clients/activeInbounds", "GET") => {
            let (children, _) = ctx.store.inbounds(t, None, 0, 500).await?;
            let active: Vec<_> = children
                .into_iter()
                .filter(|i| i.enable)
                .map(|i| json!({ "id": i.id, "tag": i.tag, "protocol": i.protocol, "port": i.port }))
                .collect();
            serde_json::to_value(active).map_err(ApiError::from)
        }

        // ------------------------------------------------ export / import
        ("clients/export", "GET") => {
            let (clients, _) = ctx.store.clients(t, "", 0, 2000).await?;
            serde_json::to_value(clients).map_err(ApiError::from)
        }
        ("clients/import", "POST") => {
            let rows = b.as_array().cloned().unwrap_or_default();
            let mut imported = 0;
            for row in rows {
                let email = row
                    .get("email")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                if email.is_empty() {
                    continue;
                }
                let c = super::clients::client_from(&row, &email);
                if ctx.store.client(t, &email).await?.is_some() {
                    ctx.store.client_update(t, &c).await?;
                } else {
                    ctx.store.client_create(t, &c).await?;
                }
                imported += 1;
            }
            Ok(json!({ "imported": imported, "__msg": "clients imported" }))
        }

        // --------------------------------------------- maintenance sweeps
        ("clients/delDepleted", "POST") => {
            let (clients, _) = ctx.store.clients(t, "", 0, 2000).await?;
            let now = crate::auth::now_secs();
            let mut deleted = 0;
            for c in clients {
                let depleted = c.expiry_time != 0 && c.expiry_time < now;
                if depleted {
                    ctx.store.client_delete(t, &c.email).await?;
                    deleted += 1;
                }
            }
            Ok(json!({ "deleted": deleted, "__msg": "depleted clients removed" }))
        }
        ("clients/delOrphans", "POST") => {
            let (clients, _) = ctx.store.clients(t, "", 0, 2000).await?;
            let mut deleted = 0;
            for c in clients {
                if ctx.store.client_inbound_ids(t, &c.email).await?.is_empty() {
                    ctx.store.client_delete(t, &c.email).await?;
                    deleted += 1;
                }
            }
            Ok(json!({ "deleted": deleted, "__msg": "orphan clients removed" }))
        }

        // ---------------------------------------------- lookups & traffic
        ("clients/renewalPreview", "POST") => {
            let (clients, _) = ctx.store.clients(t, "", 0, 2000).await?;
            let soon = crate::auth::now_secs() + 7 * 86_400;
            let due: Vec<_> = clients
                .into_iter()
                .filter(|c| c.expiry_time != 0 && c.expiry_time <= soon)
                .map(|c| {
                    json!({
                        "email": c.email,
                        "expiryTime": c.expiry_time,
                        "daysLeft": crate::billing::days_left(c.expiry_time, crate::auth::now_secs()),
                    })
                })
                .collect();
            serde_json::to_value(due).map_err(ApiError::from)
        }
        (r, "GET") if r.starts_with("clients/usageHistory/") => {
            let email = decode(&r["clients/usageHistory/".len()..]);
            match ctx.store.client_traffic(t, &email).await? {
                Some(tr) => Ok(json!({
                    "email": email,
                    "up": tr.up,
                    "down": tr.down,
                    "total": tr.total,
                    "expiryTime": tr.expiry_time,
                })),
                None => Ok(Value::Null),
            }
        }
        ("clients/lastOnline", "POST") => {
            let email = b.get("email").and_then(|v| v.as_str()).unwrap_or_default();
            let tr = ctx.store.client_traffic(t, email).await?;
            Ok(json!({ "lastOnline": tr.map(|t| t.last_online).unwrap_or(0) }))
        }
        ("clients/clientIpsByGuid", "POST") | ("clients/onlinesByGuid", "POST") => {
            // Guid lookups span tenants on upstream; here we answer for the
            // caller's own nodes only, which is the safe subset.
            let (clients, _) = ctx.store.clients(t, "", 0, 2000).await?;
            serde_json::to_value(clients).map_err(ApiError::from)
        }
        _ => Err(ApiError::NotFound),
    }
}

fn emails_of(b: &Value) -> Result<Vec<String>, ApiError> {
    b.get("emails")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .ok_or_else(|| ApiError::bad_request("`emails` must be an array of strings"))
}

fn query(route: &str, key: &str) -> Option<String> {
    route
        .split(['?', '&'])
        .find_map(|pair| pair.strip_prefix(&format!("{key}=")).map(str::to_string))
}

pub fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(decode("a%40b"), "a@b");
        assert_eq!(decode("plain"), "plain");
        assert_eq!(decode("bad%zz"), "bad%zz");
    }
}

/// Re-exported for `clients.rs` so both modules build a `Client` identically.
pub fn client_builder(b: &Value, email: &str) -> Client {
    super::clients::client_from(b, email)
}
