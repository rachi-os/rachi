use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde_json::{Map, Value, json};
use tempfile::TempDir;

use super::*;

const FAKE_TOKEN: &str = "sk-ant-oat01-FAKE-not-a-real-token";

fn key() -> Key {
    Key::from_bytes(&[7; crypto::KEY_LEN]).unwrap()
}

fn id(provider: &str, name: &str) -> AccountId {
    AccountId::new(provider, name).unwrap()
}

fn ready() -> (TempDir, Store) {
    let directory = TempDir::new().unwrap();
    let store = Store::new(directory.path().join("data"));
    store.initialize(&key()).unwrap();
    (directory, store)
}

fn login() -> Value {
    json!({"claudeAiOauth": {"accessToken": FAKE_TOKEN}})
}

fn files_under(directory: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_under(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[test]
fn store_keeps_no_plaintext_and_files_are_private() {
    let (_directory, store) = ready();
    store
        .save_login(&key(), &id("claude-code", "work"), &login())
        .unwrap();
    store.log("switch", "to work", &Map::new()).unwrap();
    store.save_meta(&json!({"accounts": {}})).unwrap();
    let files = files_under(store.data_dir());
    assert!(files.len() >= 4);
    for path in files {
        let bytes = fs::read(&path).unwrap();
        assert!(
            !bytes.windows(6).any(|window| window == b"sk-ant"),
            "{path:?}"
        );
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{path:?}");
    }
    let mode = fs::metadata(store.data_dir().join("accounts"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0);
}

#[test]
fn login_round_trips_with_a_timestamp() {
    let (_directory, store) = ready();
    let account = id("claude-code", "work");
    store.save_login(&key(), &account, &login()).unwrap();
    let loaded = store.load_login(&key(), &account).unwrap();
    assert_eq!(loaded["claudeAiOauth"]["accessToken"], FAKE_TOKEN);
    assert!(loaded["savedAt"].as_u64().unwrap() > 0);
}

#[test]
fn verify_needs_initialization_and_the_right_key() {
    let directory = TempDir::new().unwrap();
    let store = Store::new(directory.path());
    assert!(!store.initialized());
    assert_eq!(
        store.verify(&key()).unwrap_err().id(),
        "store.not_initialized"
    );
    store.initialize(&key()).unwrap();
    assert!(store.initialized());
    store.verify(&key()).unwrap();
    let other = Key::from_bytes(&[9; crypto::KEY_LEN]).unwrap();
    assert_eq!(store.verify(&other).unwrap_err().id(), "store.bad_key");
}

#[test]
fn names_are_sorted_per_provider() {
    let (_directory, store) = ready();
    assert!(store.names("claude-code").unwrap().is_empty());
    for name in ["work", "home", "a.b"] {
        store
            .save_login(&key(), &id("claude-code", name), &login())
            .unwrap();
    }
    store
        .save_login(&key(), &id("openrouter", "main"), &login())
        .unwrap();
    assert_eq!(store.names("claude-code").unwrap(), ["a.b", "home", "work"]);
    assert_eq!(store.names("openrouter").unwrap(), ["main"]);
}

#[test]
fn rename_and_remove_follow_meta_and_active() {
    let (_directory, store) = ready();
    let work = id("claude-code", "work");
    store.save_login(&key(), &work, &login()).unwrap();
    store
        .save_login(&key(), &id("claude-code", "home"), &login())
        .unwrap();
    let fields = json!({"uuid": "u-1"});
    store
        .update_account_meta(&work, fields.as_object().unwrap())
        .unwrap();
    store.set_active("claude-code", Some("work")).unwrap();

    let error = store.rename(&key(), &work, "home").unwrap_err();
    assert_eq!(error.id(), "input.invalid");

    let renamed = store.rename(&key(), &work, "job").unwrap();
    assert_eq!(renamed.name(), "job");
    assert_eq!(store.names("claude-code").unwrap(), ["home", "job"]);
    assert_eq!(store.active("claude-code").unwrap().as_deref(), Some("job"));
    assert_eq!(
        store.meta().unwrap()["accounts"]["claude-code"]["job"]["uuid"],
        "u-1"
    );
    assert_eq!(
        store.find_by_uuid("claude-code", "u-1").unwrap().as_deref(),
        Some("job")
    );
    assert_eq!(
        store.load_login(&key(), &renamed).unwrap()["claudeAiOauth"]["accessToken"],
        FAKE_TOKEN
    );

    store.remove(&renamed).unwrap();
    assert_eq!(store.names("claude-code").unwrap(), ["home"]);
    assert_eq!(store.active("claude-code").unwrap(), None);
    assert!(
        store.meta().unwrap()["accounts"]["claude-code"]
            .get("job")
            .is_none()
    );
    assert_eq!(store.find_by_uuid("claude-code", "u-1").unwrap(), None);
    assert_eq!(store.remove(&renamed).unwrap_err().id(), "store.not_found");
    assert_eq!(
        store.load_login(&key(), &renamed).unwrap_err().id(),
        "store.not_found"
    );
}

#[test]
fn remove_leaves_another_active_account_alone() {
    let (_directory, store) = ready();
    store
        .save_login(&key(), &id("claude-code", "work"), &login())
        .unwrap();
    store
        .save_login(&key(), &id("claude-code", "home"), &login())
        .unwrap();
    store.set_active("claude-code", Some("home")).unwrap();
    store.remove(&id("claude-code", "work")).unwrap();
    assert_eq!(
        store.active("claude-code").unwrap().as_deref(),
        Some("home")
    );
}

#[test]
fn bad_names_are_refused() {
    let too_long = "a".repeat(33);
    for name in [
        "../evil",
        "",
        "Work",
        "-lead",
        ".lead",
        "a/b",
        too_long.as_str(),
    ] {
        let error = AccountId::new("claude-code", name).unwrap_err();
        assert_eq!(error.id(), "input.invalid", "{name:?}");
    }
    AccountId::new("claude-code", &"a".repeat(32)).unwrap();
    for provider in ["", "Claude", "a/b", "../x", "-x", "a_b"] {
        assert_eq!(
            AccountId::new(provider, "work").unwrap_err().id(),
            "input.invalid",
            "{provider:?}"
        );
    }
}

#[test]
fn the_same_name_under_two_providers_stays_apart() {
    let (_directory, store) = ready();
    let first = id("provider-a", "work");
    let second = id("provider-b", "work");
    store
        .save_login(&key(), &first, &json!({"token": "one"}))
        .unwrap();
    store
        .save_login(&key(), &second, &json!({"token": "two"}))
        .unwrap();
    assert_eq!(store.load_login(&key(), &first).unwrap()["token"], "one");
    assert_eq!(store.load_login(&key(), &second).unwrap()["token"], "two");
}

#[test]
fn a_blob_copied_to_another_provider_does_not_open() {
    let (_directory, store) = ready();
    let first = id("provider-a", "work");
    let second = id("provider-b", "work");
    store.save_login(&key(), &first, &login()).unwrap();
    let target = store.blob_path(&second);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::copy(store.blob_path(&first), &target).unwrap();
    assert_eq!(
        store.load_login(&key(), &second).unwrap_err().id(),
        "store.bad_key"
    );
}

#[test]
fn history_is_trimmed_to_the_limit() {
    let (_directory, store) = ready();
    let mut state = store.state().unwrap();
    state["history"] = Value::Array(
        (0..HISTORY_LIMIT + 50)
            .map(|index| json!({"n": index}))
            .collect(),
    );
    store.save_state(state).unwrap();
    let history = store.state().unwrap()["history"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(history.len(), HISTORY_LIMIT);
    assert_eq!(history[0]["n"], 50);
    let entry = store
        .log(
            "note",
            "hello",
            json!({"account": "work"}).as_object().unwrap(),
        )
        .unwrap();
    assert_eq!(entry["account"], "work");
    let history = store.state().unwrap()["history"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(history.len(), HISTORY_LIMIT);
    assert_eq!(history.last().unwrap()["text"], "hello");
}

#[test]
fn a_fresh_state_and_meta_have_their_defaults() {
    let (_directory, store) = ready();
    assert_eq!(
        store.state().unwrap(),
        json!({"active": {}, "history": [], "handled": {}, "resumeQueue": {}})
    );
    assert_eq!(store.meta().unwrap(), json!({"accounts": {}}));
}

#[test]
fn a_damaged_state_is_an_error_not_an_empty_state() {
    let (_directory, store) = ready();
    fs::write(store.data_dir().join("state.json"), "{not json").unwrap();
    assert_eq!(store.state().unwrap_err().id(), "internal.error");
}
