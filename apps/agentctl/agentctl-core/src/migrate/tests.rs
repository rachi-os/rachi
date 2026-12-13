use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tempfile::TempDir;

use super::*;
use crate::crypto::KEY_LEN;

/// A key source in memory: the tests never touch a keyring.
#[derive(Default)]
struct MemoryKey(RefCell<Option<Key>>);

impl KeySource for MemoryKey {
    fn load(&self) -> Result<Option<Key>, AgentError> {
        Ok(self.0.borrow().clone())
    }
    fn store(&self, key: &Key) -> Result<(), AgentError> {
        *self.0.borrow_mut() = Some(key.clone());
        Ok(())
    }
    fn remove(&self) -> Result<(), AgentError> {
        *self.0.borrow_mut() = None;
        Ok(())
    }
}

struct FixedOpener(Key);

impl CcswitchKeyOpener for FixedOpener {
    fn open(&self, _master_cred: &Path) -> Result<Key, AgentError> {
        Ok(self.0.clone())
    }
}

fn fixture_key() -> Key {
    let bytes: Vec<u8> = (0..KEY_LEN as u8).collect();
    Key::from_bytes(&bytes).unwrap()
}

fn other_key() -> Key {
    Key::from_bytes(&[9; KEY_LEN]).unwrap()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let destination = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &destination);
        } else {
            fs::copy(&path, &destination).unwrap();
        }
    }
}

/// Every file under `root` with its bytes, to compare before and after.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

struct World {
    _directory: TempDir,
    source: CcswitchDir,
    target: Store,
    keys: MemoryKey,
}

fn world() -> World {
    let directory = TempDir::new().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../agentctl/tests/fixtures/ccswitch");
    copy_tree(
        &fixture.join("data"),
        &directory.path().join("ccswitch/data"),
    );
    World {
        source: CcswitchDir::new(directory.path().join("ccswitch/data")),
        target: Store::new(directory.path().join("agentctl/data")),
        keys: MemoryKey::default(),
        _directory: directory,
    }
}

fn expected() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../agentctl/tests/fixtures/ccswitch/expected.json");
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn run(world: &World, dry_run: bool) -> Result<MigrationReport, AgentError> {
    migrate_ccswitch(
        &world.source,
        &world.target,
        &world.keys,
        &FixedOpener(fixture_key()),
        dry_run,
    )
}

fn id(name: &str) -> AccountId {
    AccountId::new("claude-code", name).unwrap()
}

#[test]
fn every_account_reads_back_equal_to_expected() {
    let world = world();
    let report = run(&world, false).unwrap();
    assert_eq!(report.key, KeyStatus::Stored);
    assert_eq!(report.count(AccountStatus::Migrated), 3);
    let expected = expected();
    for (name, login) in expected.as_object().unwrap() {
        let mut stored = world.target.load_login(&fixture_key(), &id(name)).unwrap();
        let mut wanted = login.clone();
        stored.as_object_mut().unwrap().remove("savedAt");
        wanted.as_object_mut().unwrap().remove("savedAt");
        assert_eq!(stored, wanted, "login of {name}");
    }
    assert_eq!(world.keys.load().unwrap(), Some(fixture_key()));
}

#[test]
fn meta_active_and_history_move() {
    let world = world();
    let report = run(&world, false).unwrap();
    let meta = world.target.meta().unwrap();
    assert_eq!(meta["accounts"]["claude-code"]["old.one"]["disabled"], true);
    assert_eq!(
        meta["accounts"]["claude-code"]["work"]["email"],
        "work@example.com"
    );
    assert_eq!(
        world.target.active("claude-code").unwrap().as_deref(),
        Some("home")
    );
    assert_eq!(report.active_status, ActiveStatus::Set);
    let history = world.target.state().unwrap()["history"].clone();
    let entries = history.as_array().unwrap();
    assert_eq!(entries.len(), 5);
    assert!(entries.iter().all(|entry| entry["from"] == "ccswitch"));
    assert_eq!(entries[0]["kind"], "add");
    assert_eq!(entries[4]["kind"], "switch");
}

#[test]
fn a_second_run_changes_nothing_byte_for_byte() {
    let world = world();
    run(&world, false).unwrap();
    let before = snapshot(world.target.data_dir());
    let report = run(&world, false).unwrap();
    assert_eq!(report.key, KeyStatus::Same);
    assert_eq!(report.count(AccountStatus::Unchanged), 3);
    assert_eq!(report.history_added, 0);
    assert_eq!(snapshot(world.target.data_dir()), before);
}

#[test]
fn a_dry_run_writes_nothing() {
    let world = world();
    let report = run(&world, true).unwrap();
    assert!(report.dry_run);
    assert_eq!(report.count(AccountStatus::Migrated), 3);
    assert!(!world.target.data_dir().exists());
    assert_eq!(world.keys.load().unwrap(), None);
    run(&world, false).unwrap();
    let before = snapshot(world.target.data_dir());
    run(&world, true).unwrap();
    assert_eq!(snapshot(world.target.data_dir()), before);
}

#[test]
fn a_wrong_key_is_refused_before_writing() {
    let world = world();
    let error = migrate_ccswitch(
        &world.source,
        &world.target,
        &world.keys,
        &FixedOpener(other_key()),
        false,
    )
    .unwrap_err();
    assert_eq!(error.id(), "migrate.key_rejected");
    assert!(!world.target.data_dir().exists());
    assert_eq!(world.keys.load().unwrap(), None);
}

#[test]
fn another_existing_agentctl_key_is_refused() {
    let world = world();
    world.keys.store(&other_key()).unwrap();
    world.target.initialize(&other_key()).unwrap();
    let before = snapshot(world.target.data_dir());
    let error = run(&world, false).unwrap_err();
    assert_eq!(error.id(), "migrate.key_conflict");
    assert_eq!(snapshot(world.target.data_dir()), before);
    assert_eq!(world.keys.load().unwrap(), Some(other_key()));
}

#[test]
fn a_different_login_under_the_same_name_is_a_conflict() {
    let world = world();
    world.keys.store(&fixture_key()).unwrap();
    world.target.initialize(&fixture_key()).unwrap();
    let own = serde_json::json!({"claudeAiOauth": {"accessToken": "own"}});
    world
        .target
        .save_login(&fixture_key(), &id("work"), &own)
        .unwrap();
    let report = run(&world, false).unwrap();
    assert!(report.has_conflicts());
    assert_eq!(report.count(AccountStatus::Migrated), 2);
    let kept = world
        .target
        .load_login(&fixture_key(), &id("work"))
        .unwrap();
    assert_eq!(kept["claudeAiOauth"]["accessToken"], "own");
    assert!(world.target.meta().unwrap()["accounts"]["claude-code"]["work"].is_null());
}

#[test]
fn the_files_of_ccswitch_are_untouched() {
    let world = world();
    let before = snapshot(world.source.data_dir());
    run(&world, false).unwrap();
    run(&world, false).unwrap();
    assert_eq!(snapshot(world.source.data_dir()), before);
}

#[test]
fn the_report_holds_no_secret() {
    let world = world();
    let report = run(&world, false).unwrap();
    let text = format!("{}{}", report.to_value(), report.to_text());
    assert!(!text.contains("sk-ant"));
}

#[test]
fn the_source_directory_follows_the_environment() {
    let env = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    };
    let home = Path::new("/home/user");
    assert_eq!(
        CcswitchDir::from_env(&env(&[("CCSWITCH_HOME", "/t")]), home).data_dir(),
        Path::new("/t/data")
    );
    assert_eq!(
        CcswitchDir::from_env(&env(&[("XDG_DATA_HOME", "/d")]), home).data_dir(),
        Path::new("/d/ccswitch")
    );
    assert_eq!(
        CcswitchDir::from_env(&env(&[]), home).data_dir(),
        Path::new("/home/user/.local/share/ccswitch")
    );
}

#[test]
fn a_plain_credential_needs_the_switch() {
    let world = world();
    let cred = world.source.master_cred();
    let refused = CredOpener::from_env(&Default::default()).open(&cred);
    assert_eq!(refused.unwrap_err().id(), "migrate.plain_key_refused");
    let switched = [("AGENTCTL_INSECURE_PLAIN_KEY".to_owned(), "1".to_owned())].into();
    assert_eq!(
        CredOpener::from_env(&switched).open(&cred).unwrap(),
        fixture_key()
    );
}
