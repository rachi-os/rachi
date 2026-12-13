//! Ported from ccswitch's `test_profile.py`, case by case, with a fixed "now".
//! The `fmt` assertions of `test_human_text` and the login-expiry test belong
//! to the presentation layer and are not part of this module.

use agentctl_core::time::Moment;
use serde_json::{Value, json};

use super::{EndKind, Ending, FetchError, Period, Probe, ProfileRequest, Snapshot, ends, probe};
use crate::claude_code::plan::plan_label;

fn now() -> Moment {
    Moment::new(2026, 11, 10, 16, 0, 0).unwrap()
}

fn payload() -> Value {
    json!({
        "account": {"email": "a@example.com", "has_claude_max": true, "has_claude_pro": false},
        "organization": {
            "name": "a org",
            "organization_type": "claude_max",
            "billing_type": "apple_subscription",
            "rate_limit_tier": "default_claude_max_20x",
            "seat_tier": null,
            "subscription_status": null,
            "subscription_created_at": "2026-10-17T17:31:15.251872Z",
            "claude_code_trial_ends_at": null,
            "claude_code_trial_duration_days": null,
            "has_extra_usage_enabled": true,
        },
    })
}

fn dated(started: &str, trial_ends: &str, status: &str) -> Snapshot {
    Snapshot {
        started_at: Moment::parse(started).map_or_else(String::new, |moment| moment.to_string()),
        trial_ends_at: trial_ends.to_string(),
        status: status.to_string(),
        ..Snapshot::default()
    }
}

fn at_text(ending: &Ending) -> String {
    ending
        .at
        .map_or_else(String::new, |moment| moment.to_string())
}

#[test]
fn parse_profile_payload() {
    let snapshot = Snapshot::parse(&payload());
    assert_eq!(snapshot.plan, "Max 20x");
    assert_eq!(snapshot.org_type, "claude_max");
    assert_eq!(snapshot.billing, "apple_subscription");
    assert!(snapshot.started_at.starts_with("2026-10-17T17:31:15"));
    assert!(snapshot.extra_usage);
    assert_eq!(snapshot.org, "a org");
    assert_eq!(snapshot.billing_label(), "Apple");
}

#[test]
fn plan_label_sources() {
    assert_eq!(
        plan_label("default_claude_max_5x", "claude_max", "max"),
        "Max 5x"
    );
    assert_eq!(plan_label("default_claude_ai", "claude_pro", "pro"), "Pro");
    assert_eq!(plan_label("", "claude_team", ""), "Team");
    assert_eq!(plan_label("", "", "enterprise"), "Enterprise");
    assert_eq!(plan_label("", "", ""), "");
}

#[test]
fn from_login_reads_the_files_claude_code_writes() {
    let oauth = json!({"subscriptionType": "pro", "rateLimitTier": "default_claude_ai"});
    let account = json!({
        "organizationType": "claude_pro",
        "billingType": "stripe",
        "subscriptionCreatedAt": "2026-02-03T08:00:00Z",
        "claudeCodeTrialEndsAt": null,
        "hasExtraUsageEnabled": false,
    });
    let snapshot = Snapshot::from_login(&oauth, &account);
    assert_eq!(snapshot.plan, "Pro");
    assert_eq!(snapshot.billing, "stripe");
    assert!(snapshot.started_at.starts_with("2026-02-03"));
}

#[test]
fn merge_prefers_the_later_snapshot_but_keeps_known_fields() {
    let old = Snapshot::from_login(
        &json!({"subscriptionType": "pro"}),
        &json!({"organizationRole": "admin"}),
    );
    let parsed = Snapshot::parse(&payload());
    let merged = Snapshot::merge(&[Some(&old), Some(&parsed)]);
    assert_eq!(merged.plan, "Max 20x");
    assert_eq!(merged.role, "admin");
    assert_eq!(Snapshot::merge(&[Some(&parsed), None]).plan, "Max 20x");
}

#[test]
fn renewal_is_the_next_anniversary_of_the_start() {
    let snapshot = Snapshot::parse(&payload());
    let monthly = ends(&snapshot, Period::Monthly, &now());
    assert!(at_text(&monthly).starts_with("2026-11-17"));
    assert_eq!(monthly.kind, Some(EndKind::Renewal));
    assert!(monthly.estimated);
    assert!(at_text(&ends(&snapshot, Period::Yearly, &now())).starts_with("2027-10-17"));
    assert_eq!(ends(&snapshot, Period::Off, &now()), Ending::NONE);
    let clamped = dated("2026-01-31T12:00:00Z", "", "");
    assert!(at_text(&ends(&clamped, Period::Monthly, &now())).starts_with("2026-11-30"));
    assert_eq!(
        at_text(&ends(&Snapshot::default(), Period::Monthly, &now())),
        ""
    );
}

#[test]
fn trial_beats_renewal_and_is_exact() {
    let snapshot = dated("2026-10-17T00:00:00Z", "2026-11-20T00:00:00Z", "");
    let ending = ends(&snapshot, Period::Monthly, &now());
    assert_eq!(
        (ending.kind, ending.estimated),
        (Some(EndKind::Trial), false)
    );
    assert!(at_text(&ending).starts_with("2026-11-20"));
    let past = Snapshot {
        trial_ends_at: "2026-01-01T00:00:00Z".to_string(),
        ..snapshot
    };
    assert_eq!(
        ends(&past, Period::Monthly, &now()).kind,
        Some(EndKind::Renewal)
    );
}

#[test]
fn canceled_subscription_is_named_as_such() {
    let snapshot = dated("2026-10-17T00:00:00Z", "", "canceled");
    assert_eq!(
        ends(&snapshot, Period::Monthly, &now()).kind,
        Some(EndKind::Canceled)
    );
}

#[test]
fn probe_errors() {
    let unauthorized = |_: &ProfileRequest| Err(FetchError::Http(401));
    assert_eq!(
        probe("t", &unauthorized),
        Probe::Failed {
            auth: true,
            error: "sign-in expired or revoked".to_string()
        }
    );
    let empty = |_: &ProfileRequest| Ok(json!({}));
    assert!(matches!(
        probe("t", &empty),
        Probe::Failed { auth: false, .. }
    ));
    let full = |_: &ProfileRequest| Ok(payload());
    let Probe::Found(snapshot) = probe("t", &full) else {
        panic!("a full payload must be found");
    };
    assert_eq!(snapshot.plan, "Max 20x");
}

#[test]
fn probe_sends_the_documented_request_and_names_other_failures() {
    let echo = |request: &ProfileRequest| {
        assert_eq!(request.url, "https://api.anthropic.com/api/oauth/profile");
        assert!(
            request
                .headers
                .contains(&("Authorization".into(), "Bearer t".into()))
        );
        assert!(
            request
                .headers
                .contains(&("anthropic-beta".into(), "oauth-2025-04-20".into()))
        );
        Err(FetchError::Http(500))
    };
    let Probe::Failed { auth, error } = probe("t", &echo) else {
        panic!("a 500 is a failure");
    };
    assert!(!auth);
    assert_eq!(error, "server answered 500");
    let offline = |_: &ProfileRequest| Err(FetchError::Unreachable("timeout".to_string()));
    let Probe::Failed { error, .. } = probe("t", &offline) else {
        panic!("offline is a failure");
    };
    assert_eq!(error, "no connection: timeout");
}

#[test]
fn free_plan_has_nothing_to_renew() {
    let free = Snapshot::parse(&json!({
        "account": {"has_claude_pro": false, "has_claude_max": false},
        "organization": {
            "organization_type": "claude_free",
            "billing_type": "none",
            "subscription_status": "canceled",
            "subscription_created_at": "2026-10-09T10:00:00Z",
        },
    }));
    assert_eq!(free.plan, "Free");
    assert!(free.is_free());
    assert_eq!(free.billing_label(), "");
    assert_eq!(ends(&free, Period::Monthly, &now()), Ending::NONE);
    assert!(!Snapshot::parse(&payload()).is_free());
}

#[test]
fn moment_reads_offsets_and_steps_months() {
    let moment = Moment::parse("2026-10-17T20:00:00+03:00").unwrap();
    assert_eq!(moment.to_string(), "2026-10-17T17:00:00+00:00");
    assert_eq!(
        Moment::parse("2026-10-17").unwrap().to_string(),
        "2026-10-17T00:00:00+00:00"
    );
    assert_eq!(Moment::parse("not a date"), None);
    assert_eq!(Moment::parse("2026-02-30T00:00:00Z"), None);
    let leap = Moment::parse("2024-01-31T00:00:00Z").unwrap();
    assert!(leap.add_months(1).to_string().starts_with("2024-02-29"));
    assert!(leap.add_months(13).to_string().starts_with("2025-02-28"));
    assert_eq!(
        Moment::from_unix_seconds(0).to_string(),
        "1970-01-01T00:00:00+00:00"
    );
    assert_eq!(now().unix_seconds(), 1_794_326_400);
}
