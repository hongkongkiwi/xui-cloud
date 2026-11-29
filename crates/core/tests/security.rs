//! Security-critical behavior is tested here rather than assumed.

use xui_core::auth;
use xui_core::billing::{self, Quota};
use xui_core::tenant::{Interval, Plan};

#[test]
fn passwords_round_trip_and_reject_wrong_input() {
    let stored = auth::hash_password("correct horse battery 42!").expect("hash");
    assert!(stored.starts_with("$argon2id$"), "must be argon2id PHC: {stored}");
    assert!(auth::verify_password("correct horse battery 42!", &stored));
    assert!(!auth::verify_password("wrong horse battery 42!", &stored));
    assert!(!auth::verify_password("correct horse battery 42!", "not-a-phc-string"));
}

#[test]
fn identical_passwords_get_distinct_salts() {
    let a = auth::hash_password("same password 123!").unwrap();
    let b = auth::hash_password("same password 123!").unwrap();
    assert_ne!(a, b, "per-password salt must randomize the hash");
}

#[test]
fn password_policy_is_enforced() {
    assert!(auth::password_policy("Short1!").is_err(), "too short");
    assert!(auth::password_policy("alllowercaseonly").is_err(), "one class");
    assert!(auth::password_policy("Str0ng-Enough-22").is_ok());
}

#[test]
fn sessions_verify_and_reject_tampering() {
    let secret = "test-secret-value";
    let token = auth::issue(secret, 7, 3, "alice");
    let s = auth::verify(secret, &token).expect("valid token");
    assert_eq!(s.user_id, 7);
    assert_eq!(s.tenant_id, 3);
    assert_eq!(s.username, "alice");

    assert!(auth::verify("different-secret", &token).is_none(), "wrong key");
    assert!(auth::verify(secret, "v9.deadbeef.00").is_none(), "bad version");

    let mut tampered = token.to_string();
    let last = tampered.pop().unwrap();
    tampered.push(if last == 'a' { 'b' } else { 'a' });
    assert!(auth::verify(secret, &tampered).is_none(), "modified signature");
}

#[test]
fn api_keys_are_hashable_and_redacted() {
    let k = xui_core::security::mint_api_key();
    assert!(k.plaintext.starts_with("xux_live_"));
    assert_eq!(k.hash, xui_core::security::key_hash(&k.plaintext));
    assert!(k.plaintext.len() > 17, "prefix must be shorter than the key");
    assert_eq!(xui_core::security::redact(&k.plaintext).len(), 9);
}

#[test]
fn rate_limiter_saturates_then_recovers() {
    let mut rl = xui_core::security::RateLimiter::new(3, 60);
    for _ in 0..3 {
        assert!(rl.check("ip", 1_000).is_ok());
    }
    assert!(rl.check("ip", 1_000).is_err(), "4th hit must fail");
    assert!(rl.check("ip", 1_061).is_ok(), "window must reset");
}

fn plan() -> Plan {
    Plan {
        id: 1,
        name: "Hostel".into(),
        slug: "hostel".into(),
        price_cents: 1_500,
        currency: "USD".into(),
        interval: "monthly".into(),
        traffic_bytes: 0,
        client_limit: 50,
        inbound_limit: 10,
        node_limit: 2,
        tenant_limit: 1,
        enable: true,
        created_at: 0,
    }
}

#[test]
fn quota_counts_and_rejects() {
    let p = plan();
    assert_eq!(billing::can_add_client(&p, 49), Quota::Ok);
    assert_eq!(billing::can_add_client(&p, 50), Quota::Exceeded {
        resource: "clients",
        limit: 50,
        current: 50,
    });
}

#[test]
fn zero_limit_means_unlimited() {
    let mut p = plan();
    p.client_limit = 0;
    assert_eq!(billing::can_add_client(&p, 100_000), Quota::Ok);
}

#[test]
fn proration_is_bounded() {
    assert_eq!(billing::prorate(3_000, 30, 30), 3_000);
    assert_eq!(billing::prorate(3_000, 30, 15), 1_500);
    assert_eq!(billing::prorate(3_000, 30, 0), 0);
    assert_eq!(billing::prorate(3_000, 30, 99), 3_000, "clamped to period");
}

#[test]
fn intervals_map_to_months() {
    assert_eq!(Interval::Monthly.months(), 1);
    assert_eq!(Interval::Quarterly.months(), 3);
    assert_eq!(Interval::Yearly.months(), 12);
}
