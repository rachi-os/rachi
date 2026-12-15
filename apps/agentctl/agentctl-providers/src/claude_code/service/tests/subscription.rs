//! Ports of the subscription tests: plan level, renewal date, billing period, trial.

use agentctl_core::time::Moment;
use serde_json::json;

use super::*;

fn ends_at(rig: &Rig, name: &str) -> Option<Moment> {
    Moment::parse(&rig.account(name).subscription.ends_at)
}

// test_status_reports_plan_level_and_renewal
#[test]
fn status_reports_plan_level_and_renewal() {
    let mut rig = Rig::new();
    rig.api.plans.lock().unwrap().insert(
        "alice".into(),
        json!({"rate_limit_tier": "default_claude_max_20x"}),
    );
    rig.service.collect(None, true).unwrap();
    let alice = rig.account("alice");
    assert_eq!(alice.plan, "Max 20x");
    assert_eq!(alice.subscription.billing_label, "card");
    // The API profile wins over the snapshot in the login files (which says Pro).
    assert!(alice.subscription.started_at.starts_with("2026-01-15"));
    assert_eq!(alice.subscription.ends_kind, "renewal");
    assert!(alice.subscription.estimated);
    assert!(ends_at(&rig, "alice").unwrap() > Moment::now());
    assert_eq!(rig.account("bob").plan, "Max 5x");
}

// test_plan_comes_from_the_login_files_without_network
#[test]
fn plan_comes_from_the_login_files_without_network() {
    let rig = Rig::new();
    // As if the endpoint were never reached.
    let mut fields = serde_json::Map::new();
    fields.insert("profile".into(), serde_json::Value::Null);
    rig.service
        .store()
        .update_account_meta(&id("bob"), &fields)
        .unwrap();
    let bob = rig.account("bob").subscription;
    assert_eq!(bob.plan, "Pro"); // from oauthAccount in ~/.claude.json
    assert!(bob.started_at.starts_with("2026-02-03"));
    assert_eq!(bob.billing_label, "card");
}

// test_yearly_billing_moves_the_renewal_a_year_out
#[test]
fn yearly_billing_moves_the_renewal_a_year_out() {
    // Fixed: in the month before the anniversary both periods renew on the same day.
    let clock = ManualClock::at(Moment::parse("2026-06-01T00:00:00Z").unwrap());
    let mut rig = Rig::with_clock(unexpected_renewer(), Box::new(clock));
    let monthly = ends_at(&rig, "bob").unwrap();
    assert!(monthly.to_string().starts_with("2026-06-15"));
    rig.service.set_billing("bob", "yearly").unwrap();
    let yearly = rig.account("bob").subscription;
    assert_eq!(yearly.period, "yearly");
    assert!(yearly.ends_at.starts_with("2027-01-15"));
    rig.service.set_billing("bob", "off").unwrap();
    let off = rig.account("bob").subscription;
    assert_eq!(off.ends_at, "");
    assert_eq!(off.plan, "Max 5x");
    assert_eq!(
        rig.service.set_billing("bob", "weekly").unwrap_err().id(),
        "input.invalid"
    );
}

// test_trial_end_date_is_exact
#[test]
fn trial_end_date_is_exact() {
    let rig = Rig::new();
    let ends = Moment::from_millis(Moment::now().millis() + 9 * 86_400_000).to_string();
    let mut fields = serde_json::Map::new();
    fields.insert(
        "profile".into(),
        json!({"trialEndsAt": ends, "trialDays": 30}),
    );
    rig.service
        .store()
        .update_account_meta(&id("bob"), &fields)
        .unwrap();
    let bob = rig.account("bob").subscription;
    assert_eq!(bob.ends_kind, "trial");
    assert!(!bob.estimated);
    assert_eq!(bob.ends_at, ends);
}
