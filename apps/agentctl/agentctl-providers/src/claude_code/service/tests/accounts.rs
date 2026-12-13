//! Ports of the account tests: saving, switching, drift, duplicates, the lock.

use std::collections::HashMap;
use std::fs;

use agentctl_core::crypto::Key;
use agentctl_core::keys::{KeySource, PlainFileKey};
use agentctl_core::policy::Policy;
use serde_json::Value;

use super::*;

// test_add_and_use_swaps_only_login
#[test]
fn add_and_use_swaps_only_login() {
    let mut rig = Rig::new();
    assert_eq!(rig.service.status().unwrap().active.as_deref(), Some("bob"));
    rig.service.use_account("alice", "manually").unwrap();
    assert_eq!(rig.claude.live_token(), "sk-ant-oat-alice-1");
    let creds = read_json(&rig.claude.credentials);
    assert_eq!(
        creds["mcpOAuth"],
        serde_json::json!({"srv": {"token": "mcp-secret"}})
    );
    assert_eq!(read_json(&rig.claude.claude_json)["theme"], "dark");
    let status = rig.service.status().unwrap();
    assert_eq!(status.active.as_deref(), Some("alice"));
    let first_windows: HashMap<_, _> = status
        .accounts
        .iter()
        .map(|account| (account.name.clone(), account.limits[0].used))
        .collect();
    assert_eq!(
        first_windows,
        HashMap::from([("alice".into(), 0.1), ("bob".into(), 0.1)])
    );
}

// test_refreshed_tokens_are_kept_on_switch
#[test]
fn refreshed_tokens_are_kept_on_switch() {
    let mut rig = Rig::new();
    rig.claude.sign_in("bob", "2", FAR); // Claude Code rotated bob's tokens
    rig.service.use_account("alice", "manually").unwrap();
    let stored = rig
        .service
        .store()
        .load_login(&rig.key, &id("bob"))
        .unwrap();
    assert_eq!(stored["claudeAiOauth"]["accessToken"], "sk-ant-oat-bob-2");
    rig.service.use_account("bob", "manually").unwrap();
    assert_eq!(rig.claude.live_token(), "sk-ant-oat-bob-2");
}

// test_drift_follows_real_login
#[test]
fn drift_follows_real_login() {
    let mut rig = Rig::new();
    rig.claude.sign_in("alice", "1", FAR);
    assert_eq!(rig.service.sync_active().unwrap().as_deref(), Some("alice"));
    rig.claude.sign_in("carol", "1", FAR);
    assert_eq!(rig.service.sync_active().unwrap(), None);
    assert_eq!(
        rig.service.status().unwrap().unknown_login.as_deref(),
        Some("carol@example.com")
    );
}

// test_duplicate_login_rejected
#[test]
fn duplicate_login_is_rejected() {
    let mut rig = Rig::new();
    let error = rig.service.add("bob2", false).unwrap_err();
    assert_eq!(error.id(), "input.invalid");
    assert!(error.message().contains("already saved as"));
}

// test_locked_blocks_switching
#[test]
fn locked_blocks_switching() {
    let mut rig = Rig::new();
    rig.service.lock().unwrap();
    let error = rig.service.use_account("alice", "manually").unwrap_err();
    assert_eq!(error.id(), "service.locked");
    assert!(rig.service.status().unwrap().locked);
}

// not in Python: the key comes from a KeySource, and a wrong key opens nothing
#[test]
fn unlock_takes_the_key_of_a_source_and_refuses_a_wrong_one() {
    let mut rig = Rig::new();
    rig.service.lock().unwrap();
    let env = HashMap::from([("AGENTCTL_INSECURE_PLAIN_KEY".to_string(), "1".to_string())]);
    let source = PlainFileKey::from_env(&env, &rig.paths.data_dir).unwrap();
    source.store(&Key::from_bytes(&[9; 32]).unwrap()).unwrap();
    assert_eq!(
        rig.service.unlock_from(&source).unwrap_err().id(),
        "store.bad_key"
    );
    assert!(rig.service.is_locked());
    source.store(&rig.key).unwrap();
    assert!(!rig.service.unlock_from(&source).unwrap().locked);
}

// not in Python: set_config validates first and writes policy.toml
#[test]
fn set_config_writes_policy_and_refuses_a_bad_value() {
    let mut rig = Rig::new();
    let status = rig
        .service
        .set_config(&[("auto_switch", "true"), ("switch_at", "90")])
        .unwrap();
    assert_eq!(status.config["auto_switch"], true);
    assert_eq!(status.config["switch_at"], 0.9);
    let saved = Policy::load(&rig.paths.config_dir.join("policy.toml")).unwrap();
    assert!(saved.auto_switch);
    let error = rig
        .service
        .set_config(&[("dry_run", "true"), ("switch_at", "10")])
        .unwrap_err();
    assert_eq!(error.id(), "input.invalid");
    let saved = Policy::load(&rig.paths.config_dir.join("policy.toml")).unwrap();
    assert!(
        !saved.dry_run,
        "nothing is written when one change is invalid"
    );
}

// not in Python: the status and status.json never carry a token
#[test]
fn status_carries_no_token() {
    let mut rig = Rig::new();
    rig.service.collect(None, true).unwrap();
    let status = serde_json::to_string(&rig.service.status().unwrap()).unwrap();
    assert!(!status.contains("sk-ant"));
    let file = fs::read_to_string(rig.paths.runtime_dir.join("status.json")).unwrap();
    assert!(!file.contains("sk-ant"));
    let document: Value = serde_json::from_str(&file).unwrap();
    assert!(document.get("history").is_none());
    assert_eq!(document["active"], "bob");
}

// not in Python: the clock is a seam; a reading 20 minutes old is stale
#[test]
fn the_clock_decides_what_is_stale() {
    let clock = ManualClock::now();
    let rig = Rig::with_clock(unexpected_renewer(), Box::new(clock.clone()));
    assert!(!rig.account("bob").stale);
    clock.advance(20 * 60_000);
    assert!(rig.account("bob").stale);
}
