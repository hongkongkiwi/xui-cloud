//! Dynamic node lifecycle.
//!
//! A dynamic node is created on demand and released when it is not needed.
//! "Not needed" is deliberately explicit:
//!
//! - no client has been seen connected for `idle_seconds`
//! - it has run longer than `max_runtime_seconds` (0 = no cap)
//! - it has spent more than `monthly_budget_cents` this month
//!
//! Every decision is a pure function so it can be tested without a provider or
//! a clock, and every scale-down is recorded with the reason so billing can be
//! reconciled rather than guessed at.

use crate::models::NodeProvision;
use crate::providers::{Instance, InstanceState, NodeProvider, ProviderCredentials};

/// What the panel should do with one dynamic node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Nothing to do; leave it as it is.
    Hold,
    /// Provision it: it is wanted and absent.
    Create,
    /// Resume it: it exists but is stopped and wanted.
    Start,
    /// Release it: it is running but not needed.
    Stop,
    /// Delete it: it is past a hard cap and should not come back.
    Destroy,
}

/// Why an action was taken, recorded for billing and for the operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Wanted,
    Idle,
    MaxRuntime,
    BudgetExhausted,
    OperatorDisabled,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Wanted => "wanted",
            Reason::Idle => "idle",
            Reason::MaxRuntime => "max_runtime",
            Reason::BudgetExhausted => "budget_exhausted",
            Reason::OperatorDisabled => "operator_disabled",
        }
    }
}

/// Inputs to one lifecycle decision. All times are unix seconds.
#[derive(Debug, Clone, Copy)]
pub struct Decision {
    pub now: i64,
    pub node_enabled: bool,
    pub is_dynamic: bool,
    pub idle_seconds: i64,
    pub last_active: i64,
    pub max_runtime_seconds: i64,
    pub running_since: i64,
    pub monthly_budget_cents: i64,
    pub spent_cents: i64,
    pub wanted: bool,
}

/// Decide what to do with one node.
pub fn decide(d: &Decision) -> (Action, Reason) {
    if !d.is_dynamic {
        return (Action::Hold, Reason::Wanted);
    }
    if !d.node_enabled {
        return (Action::Stop, Reason::OperatorDisabled);
    }

    let idle_for = if d.last_active == 0 {
        // Never seen a client: treat creation as the idle epoch.
        d.now.saturating_sub(d.running_since)
    } else {
        d.now.saturating_sub(d.last_active)
    };

    if d.monthly_budget_cents > 0 && d.spent_cents >= d.monthly_budget_cents {
        return (Action::Stop, Reason::BudgetExhausted);
    }
    if d.max_runtime_seconds > 0 && d.running_since > 0 {
        if d.now.saturating_sub(d.running_since) >= d.max_runtime_seconds {
            return (Action::Stop, Reason::MaxRuntime);
        }
    }
    // Idle release applies whether or not the node is "wanted": wanting a node
    // is not a reason to keep paying for it with no clients on it.
    if idle_for >= d.idle_seconds.max(60) {
        return (Action::Stop, Reason::Idle);
    }
    if d.wanted {
        return (Action::Hold, Reason::Wanted);
    }
    (Action::Hold, Reason::Wanted)
}

/// Credentials for a tenant's provider, read from settings.
pub fn credentials_for(tenant_id: i64, provider: &str) -> ProviderCredentials {
    // Settings keys: `provider.<name>.apiKey` etc. Kept out of the model so a
    // credential never lands in a node row that gets serialised.
    let _ = tenant_id;
    ProviderCredentials {
        api_key: std::env::var(format!("{}_API_KEY", provider.to_ascii_uppercase()))
            .ok()
            .unwrap_or_default(),
        base_url: std::env::var(format!("{}_BASE_URL", provider.to_ascii_uppercase()))
            .ok()
            .unwrap_or_default(),
        workspace: std::env::var(format!("{}_WORKSPACE", provider.to_ascii_uppercase()))
            .ok()
            .unwrap_or_default(),
    }
}

/// Bring one provision to its desired state using the provider.
///
/// Returns the reason an action was taken, if any. Provider errors are
/// returned so the caller can record `last_error` instead of silently
/// believing the node moved.
pub async fn reconcile<T: crate::transport::HttpTransport>(
    transport: &T,
    provision: &NodeProvision,
    provider: &dyn NodeProvider,
    creds: &ProviderCredentials,
    state: InstanceState,
    wanted: bool,
    now: i64,
) -> Result<(Action, Reason, Option<String>), crate::error::ApiError> {
    let decision = Decision {
        now,
        node_enabled: wants_enabled(provision),
        is_dynamic: provision.mode.eq_ignore_ascii_case("dynamic"),
        idle_seconds: provision.idle_seconds,
        last_active: provision.last_active,
        max_runtime_seconds: provision.max_runtime_seconds,
        running_since: provision.last_scale,
        monthly_budget_cents: provision.monthly_budget_cents,
        spent_cents: provision.spent_cents,
        wanted,
    };
    let mut action = decide(&decision).0;
    let reason = decide(&decision).1;

    // Trust the provider for *starting*: a wanted node whose machine is absent
    // or stopped must be created or resumed. Never let provider state cancel a
    // release — a Stop only needs the stored instance handle, and reporting
    // "missing" must not keep an idle node billing.
    action = match (action, state) {
        (Action::Hold, InstanceState::NotFound) if wanted => Action::Create,
        (Action::Hold, InstanceState::Stopped) if wanted => Action::Start,
        (a, _) => a,
    };

    match action {
        Action::Hold => Ok((action, reason, None)),
        Action::Create => {
            let inst: Instance = crate::providers::create(
                transport,
                &provision.provider,
                creds,
                &provision.template,
                &format!("{}-{}", provision.provider, provision.node_id.unwrap_or(0)),
            )
            .await?;
            // The caller persists this: without it a later stop has no handle.
            Ok((action, reason, Some(inst.id)))
        }
        Action::Start | Action::Stop | Action::Destroy => {
            if provision.instance_id.is_empty() {
                return Ok((Action::Hold, reason, None));
            }
            match action {
                Action::Start => {
                    crate::providers::lifecycle(
                        transport,
                        &provision.provider,
                        creds,
                        "start",
                        &provision.instance_id,
                    )
                    .await?
                }
                Action::Stop => {
                    crate::providers::lifecycle(
                        transport,
                        &provision.provider,
                        creds,
                        "stop",
                        &provision.instance_id,
                    )
                    .await?
                }
                Action::Destroy => {
                    crate::providers::destroy(
                        transport,
                        &provision.provider,
                        creds,
                        &provision.instance_id,
                    )
                    .await?
                }
                _ => {}
            }
            Ok((action, reason, None))
        }
    }
}

fn wants_enabled(p: &NodeProvision) -> bool {
    // A provision is "wanted" while its state is not operator-disabled.
    !p.state.eq_ignore_ascii_case("disabled")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Decision {
        Decision {
            now: 1_000_000,
            node_enabled: true,
            is_dynamic: true,
            idle_seconds: 600,
            last_active: 1_000_000,
            max_runtime_seconds: 0,
            running_since: 999_000,
            monthly_budget_cents: 0,
            spent_cents: 0,
            wanted: true,
        }
    }

    #[test]
    fn static_nodes_are_never_scaled() {
        let mut d = base();
        d.is_dynamic = false;
        d.last_active = 0;
        assert_eq!(decide(&d), (Action::Hold, Reason::Wanted));
    }

    #[test]
    fn recent_activity_holds_a_wanted_node() {
        assert_eq!(decide(&base()), (Action::Hold, Reason::Wanted));
    }

    #[test]
    fn idle_release_beats_wanted() {
        // A dynamic node with no clients is released even if "wanted";
        // otherwise it bills forever with nobody on it.
        let mut d = base();
        d.wanted = true;
        d.last_active = d.now - 601;
        assert_eq!(decide(&d), (Action::Stop, Reason::Idle));
    }

    #[test]
    fn idle_after_the_window_stops_it() {
        let mut d = base();
        d.wanted = false;
        d.last_active = d.now - 601;
        assert_eq!(decide(&d), (Action::Stop, Reason::Idle));
    }

    #[test]
    fn inside_the_window_holds() {
        let mut d = base();
        d.wanted = false;
        d.last_active = d.now - 599;
        assert_eq!(decide(&d), (Action::Hold, Reason::Wanted));
    }

    #[test]
    fn never_used_counts_from_start() {
        let mut d = base();
        d.wanted = false;
        d.last_active = 0;
        d.running_since = d.now - 601;
        assert_eq!(decide(&d), (Action::Stop, Reason::Idle));
    }

    #[test]
    fn max_runtime_wins_over_activity() {
        let mut d = base();
        d.max_runtime_seconds = 300;
        d.running_since = d.now - 300;
        assert_eq!(decide(&d), (Action::Stop, Reason::MaxRuntime));
    }

    #[test]
    fn budget_exhaustion_stops_even_a_wanted_node() {
        let mut d = base();
        d.monthly_budget_cents = 500;
        d.spent_cents = 500;
        assert_eq!(decide(&d), (Action::Stop, Reason::BudgetExhausted));
    }

    #[test]
    fn disabled_nodes_are_stopped() {
        let mut d = base();
        d.node_enabled = false;
        assert_eq!(decide(&d), (Action::Stop, Reason::OperatorDisabled));
    }

    #[test]
    fn idle_floor_is_enforced() {
        // A misconfigured 1-second idle must not thrash the provider.
        let mut d = base();
        d.idle_seconds = 1;
        d.wanted = false;
        d.last_active = d.now - 30;
        assert_eq!(decide(&d), (Action::Hold, Reason::Wanted));
    }
}
