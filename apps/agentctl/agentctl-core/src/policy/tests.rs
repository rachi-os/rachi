use std::collections::HashMap;

use proptest::prelude::*;

use super::*;
use crate::store::AccountId;
use crate::usage::{Limit, WindowKind};

const NOW: i64 = 1_792_756_800_000;
const HOUR: i64 = 3_600_000;
const PROVIDER: &str = "claude-code";

fn id(name: &str) -> AccountId {
    AccountId::new(PROVIDER, name).unwrap()
}

fn policy() -> Policy {
    Policy::default()
}

fn limit(kind: WindowKind, used: f64, resets_at_ms: i64) -> Limit {
    Limit {
        kind,
        label: String::new(),
        used,
        resets_at_ms: Some(resets_at_ms),
        aged: false,
    }
}

/// Port of the `account(session, weekly, reset_hours)` helper.
fn account(session: f64, weekly: f64, reset_hours: i64) -> AccountSnapshot {
    AccountSnapshot {
        limits: vec![
            limit(WindowKind::Session, session, NOW + reset_hours * HOUR),
            limit(WindowKind::Weekly, weekly, NOW + 100 * HOUR),
        ],
        ..AccountSnapshot::default()
    }
}

fn accounts(entries: Vec<(&str, AccountSnapshot)>) -> HashMap<AccountId, AccountSnapshot> {
    entries
        .into_iter()
        .map(|(name, snapshot)| (id(name), snapshot))
        .collect()
}

fn run(active: &str, accounts: &HashMap<AccountId, AccountSnapshot>, limit_hit: bool) -> Decision {
    decide(
        PROVIDER,
        Some(&id(active)),
        accounts,
        &policy(),
        limit_hit,
        NOW,
    )
}

/// Port of `test_stay_while_active_has_room`.
#[test]
fn stay_while_active_has_room() {
    let all = accounts(vec![
        ("a", account(0.5, 0.5, 2)),
        ("b", account(0.1, 0.1, 2)),
    ]);
    assert_eq!(run("a", &all, false).action, Action::Stay);
}

/// Port of `test_switch_to_lowest_weekly`.
#[test]
fn switch_to_lowest_weekly() {
    let all = accounts(vec![
        ("a", account(0.99, 0.5, 2)),
        ("b", account(0.1, 0.6, 2)),
        ("c", account(0.9, 0.2, 2)),
    ]);
    let decision = run("a", &all, false);
    assert_eq!(decision.action, Action::Switch);
    assert_eq!(decision.target, Some(id("c")));
}

/// Port of `test_limit_hit_forces_switch`.
#[test]
fn limit_hit_forces_switch() {
    let all = accounts(vec![
        ("a", account(0.3, 0.3, 2)),
        ("b", account(0.1, 0.1, 2)),
    ]);
    assert_eq!(run("a", &all, true).target, Some(id("b")));
}

/// Port of `test_wait_for_soonest_reset`.
#[test]
fn wait_for_soonest_reset() {
    let all = accounts(vec![
        ("a", account(1.0, 0.5, 3)),
        ("b", account(1.0, 0.5, 1)),
    ]);
    let decision = run("a", &all, false);
    assert_eq!(decision.action, Action::Wait);
    assert_eq!(decision.target, Some(id("b")));
    assert_eq!(decision.until_ms, Some(NOW + HOUR));
}

/// Port of `test_unprobed_account_is_not_a_candidate`.
#[test]
fn unprobed_account_is_not_a_candidate() {
    let all = accounts(vec![
        ("a", account(1.0, 0.5, 2)),
        ("b", AccountSnapshot::default()),
    ]);
    assert_eq!(run("a", &all, false).action, Action::Wait);
}

/// Port of `test_signed_out_account_is_left_and_never_chosen`.
#[test]
fn signed_out_account_is_left_and_never_chosen() {
    let mut signed_out_a = account(0.1, 0.1, 2);
    signed_out_a.login_expired = true;
    let mut signed_out_c = account(0.1, 0.05, 2);
    signed_out_c.login_expired = true;
    let all = accounts(vec![
        ("a", signed_out_a),
        ("b", account(0.1, 0.5, 2)),
        ("c", signed_out_c),
    ]);
    let decision = run("a", &all, false);
    assert_eq!(decision.action, Action::Switch);
    assert_eq!(decision.target, Some(id("b")));
    assert!(
        decision.reason.contains("sign-in expired"),
        "{}",
        decision.reason
    );
}

/// Port of `test_live_token_goes_before_expired_one`.
#[test]
fn live_token_goes_before_expired_one() {
    let mut expired = account(0.1, 0.05, 2);
    expired.expires_at_ms = NOW - 1;
    let mut live = account(0.1, 0.4, 2);
    live.expires_at_ms = NOW + HOUR;
    let all = accounts(vec![
        ("a", account(1.0, 0.5, 2)),
        ("b", expired),
        ("c", live),
    ]);
    assert_eq!(run("a", &all, false).target, Some(id("c")));
}

#[test]
fn a_turned_off_account_is_left_and_never_chosen() {
    let mut off = account(0.1, 0.1, 2);
    off.disabled = true;
    let mut also_off = account(0.1, 0.0, 2);
    also_off.disabled = true;
    let all = accounts(vec![
        ("a", off),
        ("b", account(0.2, 0.5, 2)),
        ("c", also_off),
    ]);
    let decision = run("a", &all, false);
    assert_eq!(decision.target, Some(id("b")));
    assert!(decision.reason.contains("turned off"));
}

#[test]
fn no_active_account_picks_the_best_one() {
    let all = accounts(vec![
        ("a", account(0.1, 0.5, 2)),
        ("b", account(0.1, 0.2, 2)),
    ]);
    let decision = decide(PROVIDER, None, &all, &policy(), false, NOW);
    assert_eq!(decision.target, Some(id("b")));
    assert!(decision.reason.contains("no active account"));
}

#[test]
fn an_elapsed_window_makes_the_active_account_usable_again() {
    let all = accounts(vec![
        ("a", account(1.0, 0.5, -1)),
        ("b", account(0.1, 0.1, 2)),
    ]);
    assert_eq!(run("a", &all, false).action, Action::Stay);
}

#[test]
fn equal_candidates_go_by_name() {
    let all = accounts(vec![
        ("a", account(1.0, 0.5, 2)),
        ("c", account(0.1, 0.1, 2)),
        ("b", account(0.1, 0.1, 2)),
    ]);
    assert_eq!(run("a", &all, false).target, Some(id("b")));
}

#[test]
fn all_exhausted_without_known_reset_waits_without_target() {
    let mut full = account(1.0, 0.5, 2);
    full.limits[0].resets_at_ms = None;
    let all = accounts(vec![("a", full)]);
    let decision = run("a", &all, false);
    assert_eq!(
        (decision.action, decision.target, decision.until_ms),
        (Action::Wait, None, None)
    );
    assert!(decision.reason.contains("reset time unknown"));
}

#[test]
fn another_provider_is_never_a_target_without_fallback() {
    let other = AccountId::new("codex", "main").unwrap();
    let mut all = accounts(vec![("a", account(1.0, 0.5, 2))]);
    all.insert(other, account(0.0, 0.0, 2));
    assert_eq!(run("a", &all, false).action, Action::Wait);
}

#[test]
fn a_fallback_account_is_used_when_the_provider_is_exhausted() {
    let other = AccountId::new("codex", "main").unwrap();
    let mut all = accounts(vec![("a", account(1.0, 0.5, 2))]);
    all.insert(other.clone(), account(0.0, 0.0, 2));
    let with_fallback = Policy {
        fallback: vec![other.clone()],
        ..policy()
    };
    let decision = decide(PROVIDER, Some(&id("a")), &all, &with_fallback, false, NOW);
    assert_eq!(decision.target, Some(other));
}

#[test]
fn a_fallback_account_competes_by_the_usual_order() {
    let other = AccountId::new("codex", "main").unwrap();
    let mut all = accounts(vec![
        ("a", account(1.0, 0.5, 2)),
        ("b", account(0.1, 0.9, 2)),
    ]);
    all.insert(other.clone(), account(0.0, 0.0, 2));
    let with_fallback = Policy {
        fallback: vec![other.clone()],
        ..policy()
    };
    let decision = decide(PROVIDER, Some(&id("a")), &all, &with_fallback, false, NOW);
    assert_eq!(decision.target, Some(other));
}

fn arbitrary_snapshot() -> impl Strategy<Value = AccountSnapshot> {
    (
        proptest::collection::vec((0.0..=1.0f64, proptest::option::of(-3i64..30)), 0..3),
        any::<bool>(),
        any::<bool>(),
        -2i64..3,
    )
        .prop_map(
            |(windows, login_expired, disabled, expiry_hours)| AccountSnapshot {
                limits: windows
                    .into_iter()
                    .map(|(used, reset_hours)| Limit {
                        kind: WindowKind::Session,
                        label: String::new(),
                        used,
                        resets_at_ms: reset_hours.map(|hours| NOW + hours * HOUR),
                        aged: false,
                    })
                    .collect(),
                login_expired,
                disabled,
                expires_at_ms: NOW + expiry_hours * HOUR,
            },
        )
}

fn arbitrary_account_id() -> impl Strategy<Value = AccountId> {
    (
        prop::sample::select(vec!["claude-code", "codex", "gemini"]),
        prop::sample::select(vec!["main", "work", "spare"]),
    )
        .prop_map(|(provider, name)| AccountId::new(provider, name).unwrap())
}

proptest! {
    /// Without `fallback` a decision never names an account of another
    /// provider; with it, only the listed ones.
    #[test]
    fn decide_never_leaves_the_provider_unless_listed(
        entries in proptest::collection::hash_map(arbitrary_account_id(), arbitrary_snapshot(), 1..9),
        fallback in proptest::collection::vec(arbitrary_account_id(), 0..3),
        active_index in 0usize..9,
        limit_hit in any::<bool>(),
    ) {
        let own: Vec<&AccountId> = entries.keys().filter(|key| key.provider() == PROVIDER).collect();
        let active = own.get(active_index % (own.len().max(1))).copied();
        for fallback_list in [Vec::new(), fallback] {
            let settings = Policy { fallback: fallback_list.clone(), ..Policy::default() };
            let decision = decide(PROVIDER, active, &entries, &settings, limit_hit, NOW);
            if let Some(target) = decision.target {
                prop_assert!(
                    target.provider() == PROVIDER || fallback_list.contains(&target),
                    "{target} chosen with fallback {fallback_list:?}"
                );
                prop_assert!(entries.contains_key(&target));
            }
        }
    }
}

mod settings {
    use super::*;

    #[test]
    fn defaults_match_ccswitch() {
        let defaults = Policy::default();
        assert!(!defaults.auto_switch && !defaults.dry_run && !defaults.keep_logins_fresh);
        assert_eq!(defaults.switch_at, 0.95);
        assert_eq!(defaults.continue_message, "continue");
        assert_eq!(defaults.interactive_mode, InteractiveMode::Ask);
        assert_eq!(defaults.on_all_exhausted, OnAllExhausted::Wait);
        assert_eq!(
            (
                defaults.collect_interval_sec,
                defaults.watch_interval_sec,
                defaults.renew_interval_sec
            ),
            (300, 30, 21_600)
        );
        assert!(defaults.fallback.is_empty());
    }

    #[test]
    fn a_file_overrides_defaults_and_keeps_the_rest() {
        let policy = Policy::from_toml(
            "auto_switch = true\nswitch_at = 90\nwatch_interval_sec = 60\n\
             interactive_mode = \"restart\"\nfallback = [\"codex/main\"]\n",
        )
        .unwrap();
        assert!(policy.auto_switch);
        assert_eq!(policy.switch_at, 0.9);
        assert_eq!(policy.watch_interval_sec, 60);
        assert_eq!(policy.interactive_mode, InteractiveMode::Restart);
        assert_eq!(
            policy.fallback,
            vec![AccountId::new("codex", "main").unwrap()]
        );
        assert_eq!(policy.collect_interval_sec, 300);
    }

    #[test]
    fn a_missing_file_is_the_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let policy = Policy::load(&directory.path().join("policy.toml")).unwrap();
        assert_eq!(policy, Policy::default());
    }

    #[test]
    fn switch_at_takes_a_share_or_percents_within_50_to_100() {
        let mut policy = Policy::default();
        policy.set("switch_at", "0.8").unwrap();
        assert_eq!(policy.switch_at, 0.8);
        policy.set("switch_at", "100").unwrap();
        assert_eq!(policy.switch_at, 1.0);
        for bad in ["49", "0.4", "101", "abc"] {
            assert_eq!(
                policy.set("switch_at", bad).unwrap_err().id(),
                "input.invalid",
                "{bad}"
            );
        }
        assert_eq!(policy.switch_at, 1.0);
    }

    #[test]
    fn intervals_are_at_least_ten_seconds() {
        let mut policy = Policy::default();
        policy.set("collect_interval_sec", "10").unwrap();
        for bad in ["9", "-5", "x"] {
            assert!(policy.set("collect_interval_sec", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn choices_text_booleans_and_unknown_keys() {
        let mut policy = Policy::default();
        assert!(policy.set("interactive_mode", "sometimes").is_err());
        assert!(policy.set("on_all_exhausted", "notify").is_ok());
        assert_eq!(policy.on_all_exhausted, OnAllExhausted::Notify);
        assert!(policy.set("continue_message", "  ").is_err());
        policy.set("auto_switch", "да").unwrap();
        assert!(policy.auto_switch);
        policy.set("auto_switch", "nope").unwrap();
        assert!(!policy.auto_switch);
        assert!(policy.set("autoSwitch", "true").is_err());
        assert!(Policy::from_toml("swich_at = 90").is_err());
        assert!(Policy::from_toml("not = [toml").is_err());
        assert!(policy.set("fallback", "codex").is_err());
        assert!(policy.set("fallback", "Codex/main").is_err());
    }
}

/// What `save` writes is read back unchanged by `load`.
#[test]
fn saved_policy_is_read_back_unchanged() {
    let mut policy = Policy::default();
    for (key, value) in [
        ("auto_switch", "true"),
        ("switch_at", "90"),
        ("interactive_mode", "restart"),
        ("on_all_exhausted", "notify"),
        ("fallback", "openrouter/main, claude-code/spare"),
        ("renew_interval_sec", "120"),
    ] {
        policy.set(key, value).unwrap();
    }
    let directory = tempfile::TempDir::new().unwrap();
    let path = directory.path().join("config/policy.toml");
    policy.save(&path).unwrap();
    assert_eq!(Policy::load(&path).unwrap(), policy);
    assert_eq!(policy.to_value()["switch_at"], 0.9);
}
