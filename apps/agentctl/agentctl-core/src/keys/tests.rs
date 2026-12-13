use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use secret_service::Error;

use super::keyring::{attributes, operation_error, unavailable};
use super::*;

fn plain(dir: &tempfile::TempDir) -> PlainFileKey {
    PlainFileKey::for_test(dir.path())
}

#[test]
fn plain_key_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let source = plain(&dir);
    let key = Key::generate();
    source.store(&key).unwrap();
    assert_eq!(source.load().unwrap(), Some(key));
}

#[test]
fn plain_key_file_is_private() {
    let dir = tempfile::tempdir().unwrap();
    plain(&dir).store(&Key::generate()).unwrap();
    let mode = std::fs::metadata(dir.path().join("master.key"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn an_absent_plain_key_is_none() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(plain(&dir).load().unwrap(), None);
}

#[test]
fn removing_the_plain_key_forgets_it_and_may_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let source = plain(&dir);
    source.store(&Key::generate()).unwrap();
    source.remove().unwrap();
    assert_eq!(source.load().unwrap(), None);
    source.remove().unwrap();
}

#[test]
fn a_damaged_plain_key_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("master.key"), b"short").unwrap();
    assert_eq!(plain(&dir).load().unwrap_err().id(), "store.bad_key");
}

#[test]
fn plain_key_needs_the_switch() {
    let dir = tempfile::tempdir().unwrap();
    let env = |value: Option<&str>| -> HashMap<String, String> {
        value
            .map(|text| ("AGENTCTL_INSECURE_PLAIN_KEY".to_owned(), text.to_owned()))
            .into_iter()
            .collect()
    };
    assert!(PlainFileKey::from_env(&env(None), dir.path()).is_none());
    assert!(PlainFileKey::from_env(&env(Some("0")), dir.path()).is_none());
    assert!(PlainFileKey::from_env(&env(Some("true")), dir.path()).is_none());
    assert!(PlainFileKey::from_env(&env(Some("1")), dir.path()).is_some());
}

#[test]
fn the_secret_service_item_is_found_by_application_and_kind() {
    let found = attributes();
    assert_eq!(found.len(), 2);
    assert_eq!(found["application"], "agentctl");
    assert_eq!(found["kind"], "master");
}

#[test]
fn a_locked_keyring_maps_to_keys_locked() {
    for error in [Error::Locked, Error::Prompt, Error::PromptDisconnected] {
        assert_eq!(operation_error(&error).id(), "keys.locked");
    }
}

#[test]
fn a_missing_service_maps_to_no_secret_service() {
    assert_eq!(unavailable(&Error::NoResult).id(), "keys.no_secret_service");
    assert_eq!(
        operation_error(&Error::Unavailable).id(),
        "keys.no_secret_service"
    );
    assert!(
        unavailable(&Error::Unavailable)
            .message()
            .contains("gnome-keyring")
    );
}

const PROBE: &str = "AGENTCTL_KEYS_TEST_PROBE";

/// Runs inside the child process of the next test; a no-op otherwise.
#[test]
fn probe_load_without_a_bus() {
    if std::env::var_os(PROBE).is_none() {
        return;
    }
    let error = SecretServiceKey.load().unwrap_err();
    assert_eq!(error.id(), "keys.no_secret_service");
}

/// A child process sees a session bus address with no socket behind it, so
/// the real keyring is never reached; the parent's environment is untouched.
#[test]
fn load_without_a_bus_is_no_secret_service() {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "keys::tests::probe_load_without_a_bus"])
        .env(PROBE, "1")
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            "unix:path=/nonexistent/agentctl-bus",
        )
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn the_environment_picks_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        data_dir: dir.path().to_path_buf(),
        config_dir: dir.path().join("config"),
        runtime_dir: dir.path().join("run"),
    };
    let env = HashMap::from([("AGENTCTL_INSECURE_PLAIN_KEY".to_owned(), "1".to_owned())]);
    let source = key_source(&env, &paths);
    let key = Key::generate();
    source.store(&key).unwrap();
    assert!(dir.path().join("master.key").exists());
}
