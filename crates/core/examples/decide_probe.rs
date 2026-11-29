//! Probe: what does the lifecycle engine decide for this provision?
use xui_core::lifecycle::{decide, Decision};

fn main() {
    let now = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let last_scale = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let d = Decision {
        now,
        node_enabled: true,
        is_dynamic: true,
        idle_seconds: 60,
        last_active: 0,
        max_runtime_seconds: 0,
        running_since: last_scale,
        monthly_budget_cents: 0,
        spent_cents: 0,
        wanted: true,
    };
    let (a, r) = decide(&d);
    println!("action={a:?} reason={} idle_for={}", r.as_str(), now - last_scale);
}
