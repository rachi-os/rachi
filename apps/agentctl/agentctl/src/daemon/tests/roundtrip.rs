//! The methods over a real socket, as `test_socket_roundtrip` of ccswitch did, and the
//! lock and unlock around them.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use serde_json::{Value, json};

use super::support::{Caller, Sandbox};
use crate::accounts::status_from_daemon;

fn account<'a>(status: &'a Value, name: &str) -> &'a Value {
    status["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == name)
        .unwrap_or_else(|| panic!("no account {name}"))
}

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn the_methods_answer_over_the_socket_like_the_service() {
    let sandbox = Sandbox::new();
    let key = sandbox.initialize_store(false);
    let running = sandbox.start();
    let mut caller = Caller::connect(running.socket());

    assert_eq!(caller.ok("status", json!({}))["locked"], true);
    assert_eq!(
        caller.call("use", json!({"name": "alice"})),
        Err(("service.locked".to_string(), 1))
    );
    assert_eq!(
        caller.call("add", json!({"name": "alice"})),
        Err(("service.locked".to_string(), 1))
    );

    sandbox.store_key(&key);
    assert_eq!(caller.ok("unlock", json!({}))["locked"], false);

    sandbox.sign_in("alice");
    caller.ok("add", json!({"name": "alice"}));
    sandbox.sign_in("bob");
    caller.ok("add", json!({"name": "bob"}));
    assert_eq!(
        caller.ok("use", json!({"name": "alice"}))["active"],
        "alice"
    );

    let disabled = caller.ok("set_enabled", json!({"name": "bob", "on": false}));
    assert_eq!(account(&disabled, "bob")["disabled"], true);

    let list = caller.ok("list", Value::Null);
    assert_eq!(list["active"], "alice");
    assert_eq!(list["accounts"].as_array().unwrap().len(), 2);

    let collected = caller.ok("collect", json!({"names": ["alice"], "force": true}));
    assert_eq!(collected["active"], "alice");
    assert_eq!(caller.ok("sessions", json!({}))["sessions"], json!([]));

    let config = caller.ok("config", json!({"changes": {"switch_at": 0.9}}));
    assert_eq!(config["config"]["switch_at"], 0.9);

    assert_eq!(
        caller.call("use", json!({"name": "nobody"})),
        Err(("store.not_found".to_string(), 2))
    );
    assert_eq!(
        caller.call("remove", json!({})).unwrap_err().0,
        "input.invalid"
    );
    assert_eq!(
        caller
            .call("continue", json!({"sessionId": "none"}))
            .unwrap_err(),
        ("service.no_session".to_string(), 2)
    );

    let socket = running.socket().clone();
    let status_file = sandbox.runtime().join("status.json");
    assert_eq!(mode(&socket), 0o600);
    assert_eq!(mode(socket.parent().unwrap()), 0o700);
    assert_eq!(mode(&status_file), 0o600);
    let written = fs::read_to_string(&status_file).unwrap();
    let status: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(status["active"], "alice");
    assert!(status.get("history").is_none());
    assert!(!written.contains("sk-ant"));

    drop(caller);
    running.stop();
    assert!(!socket.exists());
    assert!(!status_file.exists());
}

#[test]
fn a_locked_daemon_keeps_running_until_unlocked_and_locks_again() {
    let sandbox = Sandbox::new();
    let key = sandbox.initialize_store(false);
    let running = sandbox.start();
    let mut caller = Caller::connect(running.socket());

    assert_eq!(
        caller.call("add", json!({"name": "x"})).unwrap_err().0,
        "service.locked"
    );
    // The key source holds nothing yet: unlocking is refused, the daemon stays up.
    assert_eq!(
        caller.call("unlock", json!({})).unwrap_err().0,
        "store.not_initialized"
    );
    assert_eq!(caller.ok("status", json!({}))["locked"], true);

    sandbox.store_key(&key);
    assert_eq!(caller.ok("unlock", json!({}))["locked"], false);
    assert_eq!(caller.ok("lock", json!({}))["locked"], true);
    assert_eq!(
        caller.call("add", json!({"name": "x"})).unwrap_err().0,
        "service.locked"
    );

    drop(caller);
    running.stop();
}

#[test]
fn a_key_in_the_key_source_unlocks_at_the_start() {
    let sandbox = Sandbox::new();
    sandbox.initialize_store(true);
    let running = sandbox.start();
    let mut caller = Caller::connect(running.socket());
    assert_eq!(caller.ok("status", json!({}))["locked"], false);
    drop(caller);
    running.stop();
}

#[test]
fn a_change_goes_out_as_a_status_event_without_history() {
    let sandbox = Sandbox::new();
    sandbox.initialize_store(true);
    sandbox.sign_in("alice");
    let running = sandbox.start();
    let mut watcher = Caller::connect(running.socket());
    watcher
        .client()
        .subscribe(&["agentctl.status"])
        .expect("subscribed");
    let mut caller = Caller::connect(running.socket());
    caller.ok("add", json!({"name": "alice"}));

    let event = watcher
        .client()
        .next_event(Some(Duration::from_secs(5)))
        .expect("an event")
        .expect("one arrived");
    assert_eq!(event.topic, "agentctl.status");
    assert_eq!(event.data["accounts"][0]["name"], "alice");
    assert!(event.data.get("history").is_none());

    drop((watcher, caller));
    running.stop();
}

#[test]
fn status_through_the_daemon_is_the_command_line_status() {
    let sandbox = Sandbox::new();
    sandbox.initialize_store(true);
    sandbox.sign_in("alice");
    let context = sandbox.context();
    let missing = status_from_daemon(&context).expect_err("nobody answers");
    assert_eq!(missing.id(), "daemon.not_running");

    let running = sandbox.start();
    let mut caller = Caller::connect(running.socket());
    caller.ok("add", json!({"name": "alice"}));
    let report = status_from_daemon(&context).expect("the daemon answers");
    assert_eq!(report.data["accounts"][0]["name"], "alice");
    assert!(report.text.contains("alice@example.com"));

    drop(caller);
    running.stop();
}
