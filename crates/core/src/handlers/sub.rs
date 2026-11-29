//! Subscription link rendering: `panel/api/sub/:subId`.
//!
//! Returns the client's share links, plus the base64 payload a subscription
//! client fetches, so existing clients keep working.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::{Client, Inbound};
use crate::routes::Ctx;
use crate::store::Store;
use crate::transport::HttpTransport;

pub async fn handle<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    route: &str,
    method: &str,
    _body: Option<&Value>,
) -> Result<Value, ApiError> {
    if method != "GET" {
        return Err(ApiError::NotFound);
    }
    let sub_id = route.trim_start_matches("sub/").trim_end_matches('/');
    if sub_id.is_empty() {
        return Err(ApiError::bad_request("subId is required"));
    }

    // Resolve strictly inside the caller's tenant: a subscription id is not a
    // credential for another hostel's client.
    let client = ctx
        .store
        .client_by_sub_id(ctx.tenant_id, sub_id)
        .await?
        .ok_or(ApiError::NotFound)?;

    let mut links = Vec::new();
    let mut hosts = Vec::new();

    for inbound_id in ctx
        .store
        .client_inbound_ids(ctx.tenant_id, &client.email)
        .await?
    {
        let Some(ib) = ctx.store.inbound(inbound_id).await? else {
            continue;
        };
        if ib.tenant_id != ctx.tenant_id || !ib.enable || ib.exclude_from_sub {
            continue;
        }

        let (addr, port, sni) = resolve_address(ctx, &ib).await?;
        if let Some(link) = share_link(&ib, &client, &addr, port, &sni) {
            links.push(link);
        }
        hosts.push(json!({
            "inboundId": ib.id,
            "remark": ib.remark,
            "address": addr,
            "port": port,
        }));
    }

    links.sort();
    let payload = links.join("\n");
    Ok(json!({
        "subId": sub_id,
        "email": client.email,
        "enabled": client.enable,
        "expiryTime": client.expiry_time,
        "links": links,
        "hosts": hosts,
        "content": payload,
        "base64": base64(payload.as_bytes()),
    }))
}

/// Share links for one client, used by the client-links endpoint.
pub async fn links_for<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    client: &Client,
) -> Result<Value, ApiError> {
    let mut links = Vec::new();
    for inbound_id in ctx
        .store
        .client_inbound_ids(ctx.tenant_id, &client.email)
        .await?
    {
        let Some(ib) = ctx.store.inbound(inbound_id).await? else {
            continue;
        };
        if ib.tenant_id != ctx.tenant_id || !ib.enable || ib.exclude_from_sub {
            continue;
        }
        let (addr, port, sni) = resolve_address(ctx, &ib).await?;
        if let Some(link) = share_link(&ib, client, &addr, port, &sni) {
            links.push(link);
        }
    }
    links.sort();
    let payload = links.join("\n");
    Ok(json!({
        "email": client.email,
        "links": links,
        "content": payload,
        "base64": base64(payload.as_bytes()),
    }))
}

/// One share link for a specific inbound and client.
pub async fn link_for_inbound<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    ib: &Inbound,
    client: &Client,
) -> Result<Option<String>, ApiError> {
    let (addr, port, sni) = resolve_address(ctx, ib).await?;
    Ok(share_link(ib, client, &addr, port, &sni))
}

/// Pick the address a client should dial: a matching host rule, else the
/// inbound's own listen address. A loopback listen is never advertised.
async fn resolve_address<S: Store, T: HttpTransport>(
    ctx: &Ctx<'_, S, T>,
    ib: &Inbound,
) -> Result<(String, i64, String), ApiError> {
    let hosts = ctx.store.hosts(ctx.tenant_id).await?;
    let candidate = hosts
        .into_iter()
        .filter(|h| h.enable)
        .find(|h| h.tags.iter().any(|t| t == &ib.tag));

    if let Some(h) = candidate {
        let sni = if h.sni.is_empty() {
            h.host.clone()
        } else {
            h.sni.clone()
        };
        return Ok((h.address, h.port, sni));
    }
    Ok((ib.listen.clone(), ib.port, String::new()))
}

fn share_link(ib: &Inbound, client: &Client, addr: &str, port: i64, sni: &str) -> Option<String> {
    // Never hand out a link to an address only the node itself can reach.
    if is_loopback(addr) {
        return None;
    }
    let host = addr;
    let label = urlencode(&client.email);
    let settings: Value = serde_json::from_str(&ib.settings).unwrap_or(Value::Null);

    match ib.protocol.as_str() {
        "vless" => {
            let id = settings
                .get("clients")
                .and_then(|c| c.as_array())
                .and_then(|list| {
                    list.iter().find(|x| {
                        x.get("email").and_then(|e| e.as_str()) == Some(client.email.as_str())
                    })
                })
                .and_then(|c| c.get("id"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| client.id.clone())?;
            let mut q = vec!["type=tcp".to_string(), "security=tls".to_string()];
            if !sni.is_empty() {
                q.push(format!("sni={}", urlencode(sni)));
            }
            q.push("encryption=none".to_string());
            Some(format!("vless://{id}@{host}:{port}?{}#{label}", q.join("&")))
        }
        "trojan" => {
            let password = client.password.as_deref().filter(|p| !p.is_empty())?;
            let mut q = Vec::new();
            if !sni.is_empty() {
                q.push(format!("sni={}", urlencode(sni)));
            }
            Some(format!(
                "trojan://{password}@{host}:{port}?{}#{label}",
                q.join("&")
            ))
        }
        "shadowsocks" => {
            let password = client.password.as_deref().filter(|p| !p.is_empty())?;
            let method = if client.security.is_empty() {
                "chacha20-ietf-poly1305"
            } else {
                client.security.as_str()
            };
            let userinfo = base64(format!("{method}:{password}").as_bytes());
            Some(format!("ss://{userinfo}@{host}:{port}#{label}"))
        }
        _ => None,
    }
}

/// Addresses a client outside the node could never dial.
fn is_loopback(addr: &str) -> bool {
    let addr = addr.trim();
    addr.is_empty()
        || addr == "0.0.0.0"
        || addr == "::"
        || addr == "localhost"
        || addr.starts_with("127.")
        || addr == "::1"
}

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

fn base64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{base64, is_loopback, share_link, urlencode};
    use crate::models::Inbound;

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn loopback_detection() {
        assert!(is_loopback("127.0.0.1"));
        assert!(is_loopback("127.1.2.3"));
        assert!(is_loopback("::1"));
        assert!(is_loopback("localhost"));
        assert!(is_loopback("0.0.0.0"));
        assert!(is_loopback(""));
        assert!(!is_loopback("edge.example.com"));
        assert!(!is_loopback("10.0.0.5"));
    }

    #[test]
    fn labels_are_encoded() {
        assert_eq!(urlencode("a b#c"), "a%20b%23c");
    }

    #[test]
    fn loopback_is_never_advertised() {
        let ib = Inbound {
            id: 1,
            tenant_id: 1,
            user_id: 0,
            up: 0,
            down: 0,
            total: 0,
            remark: String::new(),
            enable: true,
            expiry_time: 0,
            traffic_reset: "never".into(),
            traffic_reset_day: 1,
            last_traffic_reset_time: 0,
            listen: "127.0.0.1".into(),
            port: 443,
            protocol: "vless".into(),
            settings: "{}".into(),
            stream_settings: "{}".into(),
            tag: "in".into(),
            sniffing: "{}".into(),
            node_id: None,
            sub_sort_index: 1,
            exclude_from_sub: false,
            origin_node_guid: String::new(),
            created_at: 0,
            updated_at: 0,
        };
        let mut c = crate::models::Client {
            id: Some("uuid".into()),
            security: String::new(),
            password: None,
            flow: None,
            auth: None,
            email: "u@hostel".into(),
            limit_ip: 0,
            total_gb: 0,
            expiry_time: 0,
            enable: true,
            tg_id: 0,
            sub_id: "s".into(),
            group: None,
            comment: String::new(),
            reset: 0,
            reset_day: 0,
            reset_weekday: 0,
            reset_max: 0,
            created_at: 0,
            updated_at: 0,
        };
        assert!(share_link(&ib, &c, "127.0.0.1", 443, "").is_none());
        assert!(share_link(&ib, &c, "", 443, "").is_none());

        c.password = Some("pw".into());
        let trojan = Inbound {
            protocol: "trojan".into(),
            ..ib.clone()
        };
        let link = share_link(&trojan, &c, "edge.example.com", 443, "edge.example.com")
            .expect("trojan link");
        assert!(link.starts_with("trojan://pw@edge.example.com:443?"));
        assert!(link.ends_with("#u@hostel"), "got {link}");
    }
}
