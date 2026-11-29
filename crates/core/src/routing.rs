//! Outbound routing: turning tenant rules into Xray config.
//!
//! Two shapes are supported because tenants ask for both:
//!
//! - **rules** — ordered match → egress, the Xray `routing.rules[]` shape, so
//!   it pastes into a node unchanged
//! - **direct/interface** — send everything out the raw NIC (`freedom` with no
//!   outbound override), which is what a residential egress node usually needs
//!
//! Failover is a `balancers[]` entry: Xray picks the first reachable target in
//! the list, which is exactly "fallover out traffic" without a custom loop.

use serde_json::{json, Value};

use crate::error::ApiError;
use crate::models::{OutboundProxy, RoutingRule};

/// One Xray outbound plus its tag.
#[derive(Debug, Clone, PartialEq)]
pub struct OutboundSpec {
    pub tag: String,
    pub value: Value,
}

/// Build the Xray `outbounds[]` entry for a proxy.
///
/// Only formats with a well-defined Xray mapping are emitted; an unknown kind
/// is rejected rather than silently becoming `freedom`, because a rule that
/// quietly sends traffic *direct* when a tenant asked for a proxy is a leak.
pub fn outbound_for(p: &OutboundProxy) -> Result<OutboundSpec, ApiError> {
    let tag = p.name.clone();

    let value = match p.kind.as_str() {
        "direct" => json!({ "tag": tag, "protocol": "freedom" }),
        "interface" => {
            // `freedom` bound to one NIC: traffic leaves the raw interface.
            let iface = serde_json::from_str::<Value>(&p.settings)
                .ok()
                .and_then(|v| v.get("interface").and_then(|i| i.as_str()).map(str::to_string))
                .unwrap_or_else(|| p.address.clone());
            if iface.is_empty() {
                return Err(ApiError::bad_request(
                    "interface outbound needs settings.interface or an address",
                ));
            }
            json!({
                "tag": tag,
                "protocol": "freedom",
                "settings": { "domainStrategy": "AsIs" },
                "streamSettings": { "sockopt": { "interface": iface } }
            })
        }
        "http" | "https" => json!({
            "tag": tag,
            "protocol": "http",
            "settings": {
                "servers": [{
                    "address": p.address,
                    "port": p.port,
                    "users": users(p)
                }]
            }
        }),
        "socks5" | "socks5h" => json!({
            "tag": tag,
            "protocol": "socks",
            "settings": {
                "servers": [{
                    "address": p.address,
                    "port": p.port,
                    "users": users(p)
                }]
            }
        }),
        "wireguard" => json!({
            "tag": tag,
            "protocol": "wireguard",
            "settings": serde_json::from_str(&p.settings).unwrap_or_else(|_| json!({}))
        }),
        "blackhole" => json!({ "tag": tag, "protocol": "blackhole" }),
        other => {
            return Err(ApiError::bad_request(format!(
                "unsupported outbound kind `{other}`"
            )))
        }
    };
    Ok(OutboundSpec { tag, value })
}

fn users(p: &OutboundProxy) -> Value {
    if p.username.is_empty() {
        json!([])
    } else {
        json!([{ "user": p.username, "pass": p.password }])
    }
}

/// Build one Xray routing rule.
pub fn rule_for(rule: &RoutingRule, egress_tags: &[String]) -> Result<Value, ApiError> {
    // A single target needs no balancer: point the rule straight at it, so the
    // generated config stays readable and one-hop.
    let target = if egress_tags.len() > 1 {
        format!("balancer-{}", rule.name)
    } else {
        egress_tags
            .first()
            .cloned()
            .unwrap_or_else(|| "direct".to_string())
    };

    let mut r = json!({ "type": "field", "outboundTag": target });

    match rule.match_kind.as_str() {
        "all" => {
            // An explicit catch-all: no matcher means everything.
        }
        "inboundTag" => {
            r["inboundTag"] = json!(rule.inbound_tags);
        }
        "domain" => {
            r["domain"] = json!(split_list(&rule.match_value));
        }
        "ip" => {
            r["ip"] = json!(split_list(&rule.match_value));
        }
        "clientEmail" => {
            // Xray has no client matcher; the panel resolves the inbound tags
            // the client belongs to, so this is expressed as those tags.
            r["inboundTag"] = json!(rule.inbound_tags);
        }
        other => {
            return Err(ApiError::bad_request(format!(
                "unsupported match kind `{other}`"
            )))
        }
    }
    Ok(r)
}

/// Build a balancer over a rule's ordered targets.
pub fn balancer_for(rule: &RoutingRule, egress_tags: &[String]) -> Value {
    json!({
        "tag": format!("balancer-{}", rule.name),
        "selector": egress_tags,
        "strategy": { "type": "leastPing" },
        "fallbackTag": "direct"
    })
}

/// Assemble the routing section for one node.
///
/// `proxies` are the tenant's outbound definitions, `rules` apply to this node
/// (or to every node when their `node_id` is null), already sorted by priority.
pub fn build_routing(
    proxies: &[OutboundProxy],
    rules: &[RoutingRule],
    node_id: i64,
) -> Result<Value, ApiError> {
    let mut outbounds = vec![json!({ "tag": "direct", "protocol": "freedom" })];
    let mut by_name = std::collections::HashMap::new();

    for p in proxies.iter().filter(|p| p.enable) {
        let spec = outbound_for(p)?;
        by_name.insert(spec.tag.clone(), spec.tag.clone());
        outbounds.push(spec.value);
    }

    let mut routing_rules = Vec::new();
    let mut balancers = Vec::new();

    for rule in rules
        .iter()
        .filter(|r| r.enable && r.node_id.map(|n| n == node_id).unwrap_or(true))
    {
        // Resolve each target to a real outbound tag; an unknown name is an
        // error rather than a silent `direct`, so a typo cannot leak traffic.
        let mut tags = Vec::new();
        for want in rule.targets.iter() {
            match by_name.get(want) {
                Some(tag) => tags.push(tag.clone()),
                None if want == "direct" => tags.push("direct".to_string()),
                None => {
                    return Err(ApiError::bad_request(format!(
                        "routing rule `{}` targets unknown outbound `{want}`",
                        rule.name
                    )))
                }
            }
        }
        if tags.is_empty() {
            tags.push("direct".to_string());
        }

        routing_rules.push(rule_for(rule, &tags)?);
        if rule.targets.len() > 1 || rule.strategy != "failover" {
            balancers.push(balancer_for(rule, &tags));
        }
    }

    Ok(json!({
        "outbounds": outbounds,
        "routing": {
            "domainStrategy": "AsIs",
            "rules": routing_rules,
            "balancers": balancers,
        }
    }))
}

/// Split a comma/space separated matcher list.
fn split_list(raw: &str) -> Vec<String> {
    raw.split([',', ' ', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{OutboundProxy, RoutingRule};

    fn proxy(name: &str, kind: &str) -> OutboundProxy {
        OutboundProxy {
            id: 1,
            tenant_id: 1,
            name: name.into(),
            kind: kind.into(),
            address: "10.0.0.9".into(),
            port: 1080,
            username: "u".into(),
            password: "p".into(),
            settings: "{}".into(),
            enable: true,
            created_at: 0,
        }
    }

    fn rule(name: &str, targets: &[&str]) -> RoutingRule {
        RoutingRule {
            id: 1,
            tenant_id: 1,
            node_id: None,
            name: name.into(),
            priority: 100,
            match_kind: "all".into(),
            match_value: String::new(),
            inbound_tags: vec![],
            targets: targets.iter().map(|s| s.to_string()).collect(),
            strategy: "failover".into(),
            enable: true,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn socks5_becomes_a_socks_outbound() {
        let spec = outbound_for(&proxy("res", "socks5")).unwrap();
        assert_eq!(spec.value["protocol"], "socks");
        assert_eq!(spec.value["settings"]["servers"][0]["address"], "10.0.0.9");
        assert_eq!(spec.value["settings"]["servers"][0]["users"][0]["user"], "u");
    }

    #[test]
    fn interface_uses_the_nic() {
        let mut p = proxy("nic", "interface");
        p.address = "eth0".into();
        let spec = outbound_for(&p).unwrap();
        assert_eq!(spec.value["streamSettings"]["sockopt"]["interface"], "eth0");
    }

    #[test]
    fn unknown_kind_is_rejected_not_direct() {
        assert!(outbound_for(&proxy("x", "carrier-pigeon")).is_err());
    }

    #[test]
    fn catch_all_rule_targets_a_balancer() {
        let cfg = build_routing(&[proxy("a", "socks5"), proxy("b", "socks5")], &[rule("egress", &["a", "b"])], 1).unwrap();
        assert_eq!(cfg["routing"]["rules"][0]["outboundTag"], "balancer-egress");
        assert_eq!(cfg["routing"]["balancers"][0]["selector"][0], "a");
    }

    #[test]
    fn unknown_target_is_an_error() {
        let cfg = build_routing(&[proxy("a", "socks5")], &[rule("r", &["typo"])], 1);
        let err = cfg.unwrap_err().to_string();
        assert!(err.contains("unknown outbound"), "{err}");
    }

    #[test]
    fn direct_target_is_allowed() {
        let cfg = build_routing(&[proxy("a", "socks5")], &[rule("r", &["direct"])], 1).unwrap();
        assert_eq!(cfg["routing"]["rules"][0]["outboundTag"], "direct");
    }

    #[test]
    fn node_scoped_rules_do_not_leak() {
        let mut r = rule("only-2", &["direct"]);
        r.node_id = Some(2);
        let cfg = build_routing(&[proxy("a", "socks5")], &[r], 1).unwrap();
        assert_eq!(cfg["routing"]["rules"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn direct_only_config_sends_everything_raw() {
        let cfg = build_routing(&[], &[], 1).unwrap();
        assert_eq!(cfg["outbounds"][0]["protocol"], "freedom");
        assert_eq!(cfg["routing"]["rules"].as_array().unwrap().len(), 0);
    }
}
