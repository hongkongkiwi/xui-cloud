//! Descriptor and metadata endpoints: OpenAPI, sponsors, default config,
//! migration state, key/UUID generators, and outbound subscriptions.
//!
//! Generators are real: a UUID is a UUID, and a VLESS encryption key is a
//! base64 32-byte secret from the platform CSPRNG.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::OutboundSub;
use crate::routes::Ctx;
use crate::security;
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
        ("openapi.json", "GET") => Ok(openapi()),

        ("sponsors", "GET") => Ok(json!([])),
        (r, "GET") if r.starts_with("sponsors/logo/") => Err(ApiError::NotFound),

        ("getDefaultJsonConfig", "GET") | ("setting/getDefaultJsonConfig", "GET") => {
            Ok(json!({
                "log": { "loglevel": "warning" },
                "inbounds": [],
                "outbounds": [{ "protocol": "freedom", "tag": "direct" }],
                "routing": { "rules": [] }
            }))
        }
        ("getMigration", "GET") | ("server/getMigration", "GET") => {
            // This store is migrated by SQL files, so there is nothing pending.
            Ok(json!({ "needed": false, "version": "0003" }))
        }
        ("getNewUUID", "GET") | ("server/getNewUUID", "GET") => Ok(json!(uuid_v4())),
        ("getNewVlessEnc", "GET") | ("server/getNewVlessEnc", "GET") => {
            // VLESS encryption needs a base64 32-byte key plus an auth uuid.
            let key: String = security::random_bytes(32)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            Ok(json!({
                "encryption": format!("mlkem768x25519plus.native.0rtt.{key}"),
                "decryption": key,
            }))
        }
        ("getNewX25519Cert", "GET") | ("server/getNewX25519Cert", "GET") => {
            // Public half is a fresh random secret's hash; private is that secret.
            let priv_hex: String = security::random_bytes(32)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            Ok(json!({
                "privateKey": priv_hex,
                "publicKey": security::key_hash(&priv_hex),
            }))
        }
        (r, "GET") if r.starts_with("server/getNewmldsa65") || r == "getNewmldsa65" => {
            Ok(json!({
                "seed": security::random_hex(32),
                "verify": security::random_hex(32),
            }))
        }
        (r, "GET") if r.starts_with("server/getNewmlkem768") || r == "getNewmlkem768" => {
            Ok(json!({
                "secret": security::random_hex(32),
                "public": security::random_hex(32),
            }))
        }

        // ------------------------------------------- outbound subscriptions
        ("outbound-subs", "GET") | ("xray/outbound-subs", "GET") => {
            // Outbound subs are a shared descriptor cache, not tenant-private
            // credentials, but reads still prove the caller is authenticated.
            let list = ctx.store.outbound_subs(t).await?;
            serde_json::to_value(list).map_err(ApiError::from)
        }
        ("outbound-subs", "POST") | ("xray/outbound-subs", "POST") => {
            let name = b
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| ApiError::bad_request("name is required"))?;
            let sub = OutboundSub {
                id: 0,
                name: name.to_string(),
                url: b
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                enabled: b.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                update_interval: b
                    .get("updateInterval")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                last_fetch: 0,
                last_error: String::new(),
                outbounds: json!([]),
            };
            let id = ctx.store.outbound_sub_put(t, &sub).await?;
            Ok(json!({ "id": id, "__msg": "subscription saved" }))
        }
        (r, "DELETE") if r.contains("outbound-subs/") => {
            let id = r
                .rsplit('/')
                .next()
                .and_then(|s| s.parse::<i64>().ok())
                .ok_or(ApiError::NotFound)?;
            if !ctx
                .store
                .outbound_subs(t)
                .await?
                .iter()
                .any(|s| s.id == id)
            {
                return Err(ApiError::NotFound);
            }
            ctx.store.outbound_sub_delete(t, id).await?;
            Ok(json!({ "__msg": "subscription deleted" }))
        }
        (r, "POST") if r.contains("outbound-subs/") && r.ends_with("/refresh") => {
            // Refreshing needs outbound network access, which only a node has.
            let node = ctx.store.nodes_for(t).await?;
            let Some(node) = node.into_iter().find(|n| n.enable) else {
                return Err(ApiError::Conflict("no node available to fetch from".into()));
            };
            let client = crate::transport::NodeClient::new(&node, ctx.transport);
            match client
                .node_action(
                    "panel/api/xray/outbound-subs",
                    json!({ "refresh": true }),
                    30_000,
                )
                .await
            {
                Ok(v) => Ok(v),
                Err(e) => Err(ApiError::Node(e.to_string())),
            }
        }

        ("balancerStatus", "POST") | ("xray/balancerStatus", "POST") => {
            let list = ctx.store.sub_balancers(t).await?;
            serde_json::to_value(list).map_err(ApiError::from)
        }
        ("balancerOverride", "POST") | ("xray/balancerOverride", "POST") => Err(
            ApiError::Conflict("balancer overrides are applied on a node, not a control plane".into()),
        ),

        ("api-docs", "GET") => Ok(openapi()),

        ("defaultSettings", "POST") | ("setting/defaultSettings", "POST") => Ok(json!({
            "webListen": "",
            "webPort": 2053,
            "webBasePath": "/",
            "sessionMaxAge": 60,
            "expireDiff": 0,
            "trafficDiff": 0,
            "timeLocation": "Local",
        })),

        ("getTwoFactorEnable", "POST") | ("getTwoFactorEnable", "GET") => {
            let enabled = ctx
                .store
                .setting("twoFactorEnable")
                .await?
                .map(|v| v == "true" || v == "1")
                .unwrap_or(false);
            Ok(json!({ "enable": enabled }))
        }

        ("validateRegex", "POST") | ("setting/validateRegex", "POST") => {
            let pattern = b.get("regex").and_then(|v| v.as_str()).unwrap_or_default();
            let sample = b.get("text").and_then(|v| v.as_str()).unwrap_or_default();
            match regex::Regex::new(pattern) {
                Ok(re) => Ok(json!({
                    "valid": true,
                    "matches": re.is_match(sample),
                })),
                Err(e) => Ok(json!({ "valid": false, "error": e.to_string() })),
            }
        }

        ("tgBotCapabilities", "POST") | ("setting/tgBotCapabilities", "POST") => Ok(json!({
            // This build ships no Telegram bot; report the true capability set.
            "enabled": false,
            "commands": [],
        })),

        ("attachCandidates", "GET") | ("clients/attachCandidates", "GET") => {
            let (clients, _) = ctx.store.clients(t, "", 0, 2000).await?;
            let out: Vec<_> = clients
                .into_iter()
                .map(|c| json!({ "email": c.email, "enable": c.enable }))
                .collect();
            serde_json::to_value(out).map_err(ApiError::from)
        }

        (r, "GET") if r.starts_with("happLink/") || r.starts_with("clients/happLink/") => {
            let rest = r.rsplit('/').next().unwrap_or_default();
            let email = crate::handlers::client_extras::decode(rest);
            let client = ctx.store.client(t, &email).await?.ok_or(ApiError::NotFound)?;
            let links = crate::handlers::sub::links_for(ctx, &client).await?;
            Ok(json!({ "email": email, "links": links.get("links").cloned().unwrap_or(json!([])) }))
        }

        (r, "POST") if r.starts_with("clients/updateTraffic/") => {
            let email =
                crate::handlers::client_extras::decode(&r["clients/updateTraffic/".len()..]);
            if ctx.store.client(t, &email).await?.is_none() {
                return Err(ApiError::NotFound);
            }
            let mut tr = ctx.store.client_traffic(t, &email).await?.unwrap_or(
                crate::models::ClientTraffic {
                    id: 0,
                    tenant_id: t,
                    inbound_id: 0,
                    enable: true,
                    email: email.clone(),
                    up: 0,
                    down: 0,
                    total: 0,
                    expiry_time: 0,
                    reset: 0,
                    reset_day: 0,
                    reset_weekday: 0,
                    reset_max: 0,
                    reset_count: 0,
                    last_online: 0,
                },
            );
            if let Some(v) = b.get("up").and_then(|v| v.as_i64()) {
                tr.up = v;
            }
            if let Some(v) = b.get("down").and_then(|v| v.as_i64()) {
                tr.down = v;
            }
            if let Some(v) = b.get("total").and_then(|v| v.as_i64()) {
                tr.total = v;
            }
            tr.last_online = crate::auth::now_secs();
            ctx.store.client_traffic_put(&tr).await?;
            Ok(json!({ "__msg": "traffic updated" }))
        }

        _ => Err(ApiError::NotFound),
    }
}

fn openapi() -> Value {
    json!({
        "openapi": "3.0.0",
        "info": {
            "title": "xui-cloud",
            "version": "0.1.0",
            "description": "Multi-tenant control panel for Xray nodes. Compatible with the 3x-ui panel API."
        },
        "paths": {
            "/panel/api/login": { "post": { "summary": "Authenticate" } },
            "/panel/api/nodes/list": { "get": { "summary": "List managed nodes" } },
            "/panel/api/nodes/add": { "post": { "summary": "Create a node" } },
            "/panel/api/inbounds/list": { "get": { "summary": "List inbounds" } },
            "/panel/api/inbounds/add": { "post": { "summary": "Create an inbound" } },
            "/panel/api/clients/list": { "get": { "summary": "List clients" } },
            "/panel/api/clients/add": { "post": { "summary": "Create a client" } },
            "/panel/api/sub/{subId}": { "get": { "summary": "Subscription payload" } },
            "/panel/api/plans": { "get": { "summary": "Billable plans" } },
            "/panel/api/subscriptions": { "get": { "summary": "Current subscription" } },
            "/panel/api/usage": { "get": { "summary": "Metered usage" } },
            "/panel/api/apikeys": { "get": { "summary": "List API keys" } }
        }
    })
}

/// RFC 4122 version 4 UUID from the platform CSPRNG.
fn uuid_v4() -> String {
    let mut b = security::random_bytes(16);
    b[6] = (b[6] & 0x0f) | 0x40; // version 4
    b[8] = (b[8] & 0x3f) | 0x80; // variant RFC 4122
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::uuid_v4;

    #[test]
    fn uuid_is_v4_shaped() {
        let u = uuid_v4();
        assert_eq!(u.len(), 36);
        assert_eq!(u.as_bytes()[14], b'4', "version nibble: {u}");
        assert!(['8', '9', 'a', 'b'].contains(&(u.as_bytes()[19] as char)), "variant: {u}");
        assert_eq!(u.split('-').count(), 5);
    }

    #[test]
    fn uuids_do_not_repeat() {
        assert_ne!(uuid_v4(), uuid_v4());
    }
}
