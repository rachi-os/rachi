//! Ports of the auto-switch tests: switching, dry run, ask/restart, waiting, one notice.

use agentctl_core::policy::Action;
use serde_json::Value;

use super::*;

// test_autoswitch_on_limit_stop_continues_bg
#[test]
fn autoswitch_on_limit_stop_continues_bg() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.api.set_usage("bob", 100.0, 40.0);
    rig.write_session("bg", &[limit_entry()]);
    let decision = rig.service.tick().unwrap().unwrap();
    assert_eq!(decision.action, Action::Switch);
    assert_eq!(decision.target.unwrap().name(), "alice");
    assert_eq!(rig.claude.live_token(), "sk-ant-oat-alice-1");
    assert_eq!(
        rig.rec.runs(),
        [[
            "claude stop 11111111".to_string(),
            format!("wait for pid {OWN_PID}"),
            resume_line(SESSION_ID),
        ]]
    );
    // The same stop is never continued twice.
    rig.service.tick().unwrap();
    assert_eq!(rig.rec.runs().len(), 1);
}

// test_dry_run_only_logs
#[test]
fn dry_run_only_logs() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\ndry_run = true\n");
    rig.api.set_usage("bob", 100.0, 40.0);
    rig.service.collect(None, true).unwrap();
    assert_eq!(rig.service.tick().unwrap().unwrap().action, Action::Switch);
    assert_eq!(rig.claude.live_token(), "sk-ant-oat-bob-1");
    assert!(rig.rec.runs().is_empty());
    let history = rig.service.store().state().unwrap()["history"].clone();
    assert!(
        history.as_array().unwrap().last().unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("[dry run]")
    );
}

// test_interactive_ask_mode_notifies
#[test]
fn interactive_ask_mode_notifies() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.api.set_usage("bob", 100.0, 40.0);
    rig.write_session("interactive", &[limit_entry()]);
    rig.service.tick().unwrap();
    assert!(rig.rec.runs().is_empty());
    assert_eq!(rig.rec.asked.lock().unwrap().len(), 1);
}

// test_watched_interactive_restarts_without_asking
#[test]
fn watched_interactive_restarts_without_asking() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.api.set_usage("bob", 100.0, 40.0);
    let sid = rig.write_session("interactive", &[limit_entry()]);
    rig.service.resume_after_reset(&sid, true, None).unwrap();
    rig.service.tick().unwrap();
    assert!(rig.rec.asked.lock().unwrap().is_empty());
    assert_eq!(rig.rec.runs().len(), 1);
}

// test_all_exhausted_waits
#[test]
fn all_exhausted_waits() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.api.set_all(100.0, 10.0);
    rig.service.collect(None, true).unwrap();
    assert_eq!(rig.service.tick().unwrap().unwrap().action, Action::Wait);
    assert!(
        !rig.service
            .status()
            .unwrap()
            .waiting
            .unwrap()
            .until
            .is_empty()
    );
    assert_eq!(rig.rec.sent().last().unwrap().0, "Claude: limits exhausted");
}

// test_exhausted_notice_is_sent_once
#[test]
fn exhausted_notice_is_sent_once() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.api.set_all(100.0, 10.0);
    rig.service.collect(None, true).unwrap();
    rig.service.tick().unwrap();
    // The API's reset time jitters by a minute between probes: still the same wait.
    let mut meta = rig.service.store().meta().unwrap();
    for info in meta["accounts"]["claude-code"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        for entry in info["limits"].as_array_mut().unwrap() {
            let moved = entry["resetsAtMs"].as_i64().unwrap() + 60_000;
            entry["resetsAtMs"] = Value::from(moved);
        }
    }
    rig.service.store().save_meta(&meta).unwrap();
    rig.service.tick().unwrap();
    let mut restarted = rig.restarted();
    restarted.unlock(rig.key.clone()).unwrap();
    restarted.tick().unwrap();
    let notices = rig
        .rec
        .sent()
        .iter()
        .filter(|(title, _)| title == "Claude: limits exhausted")
        .count();
    assert_eq!(notices, 1);
    assert_eq!(rig.history_kinds("wait"), 1);
}

// test_disabled_account_is_not_probed_and_not_a_target
#[test]
fn disabled_account_is_not_probed_and_not_a_target() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.service.set_enabled("alice", false).unwrap();
    assert!(rig.account("alice").disabled);

    let probed_before = rig.meta_of("alice")["probedAt"].as_i64().unwrap();
    rig.api.set_usage("alice", 10.0, 10.0);
    rig.api.set_usage("bob", 100.0, 10.0);
    rig.service.collect(None, true).unwrap();
    assert_eq!(
        rig.meta_of("alice")["probedAt"].as_i64().unwrap(),
        probed_before
    ); // left alone
    // bob is full and alice is off: nothing to switch to, so agentctl waits instead.
    assert_eq!(rig.service.tick().unwrap().unwrap().action, Action::Wait);
    assert_eq!(rig.service.status().unwrap().active.as_deref(), Some("bob"));

    // Naming the account explicitly still refreshes it, and enabling makes it a target again.
    rig.service.collect(Some(&["alice"]), true).unwrap();
    assert!(rig.meta_of("alice")["probedAt"].as_i64().unwrap() > probed_before);
    rig.service.set_enabled("alice", true).unwrap();
    let decision = rig.service.tick().unwrap().unwrap();
    assert_eq!(decision.action, Action::Switch);
    assert_eq!(decision.target.unwrap().name(), "alice");
    assert_eq!(
        rig.service.status().unwrap().active.as_deref(),
        Some("alice")
    );
}

// test_disabling_the_active_account_switches_away
#[test]
fn disabling_the_active_account_switches_away() {
    let mut rig = Rig::new();
    rig.policy("auto_switch = true\n");
    rig.service.collect(None, true).unwrap();
    assert_eq!(rig.service.status().unwrap().active.as_deref(), Some("bob"));
    rig.service.set_enabled("bob", false).unwrap();
    let decision = rig.service.tick().unwrap().unwrap();
    assert_eq!(decision.action, Action::Switch);
    assert_eq!(decision.target.unwrap().name(), "alice");
    assert!(decision.reason.contains("turned off"));
    assert_eq!(
        rig.service.status().unwrap().active.as_deref(),
        Some("alice")
    );
}
