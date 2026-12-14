//! The system revision bump a pacman hook calls (05.3 open question 3, proposal).

use std::fs;
use std::path::PathBuf;

use rachi_plugin::install::Layout;
use rachi_plugin::receipt::{self, ReceiptState};
use rachi_plugin::revision::{self, PlaceState};
use rachi_plugin::system;
use tempfile::TempDir;

struct Machine {
    root: TempDir,
}

impl Machine {
    fn new() -> Self {
        Self {
            root: TempDir::new().unwrap(),
        }
    }

    fn layout(&self) -> Layout {
        Layout {
            plugins_dir: self.root.path().join("usr/plugins"),
            receipts_dir: self.root.path().join("var/plugins"),
            revision_file: self.root.path().join("var/plugins/revision.json"),
        }
    }

    fn marker(&self) -> PathBuf {
        self.root.path().join("run/plugin-transaction.json")
    }

    fn package(&self, id: &str, version: &str, body: &str) {
        let directory = self.layout().plugins_dir.join(id);
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("manifest.json"),
            format!(
                r#"{{"schemaVersion":1,"id":"{id}","version":"{version}","api":"1","kinds":["service"]}}"#
            ),
        )
        .unwrap();
        fs::write(directory.join("Widget.qml"), body).unwrap();
    }

    fn revision(&self) -> u64 {
        match revision::read(&self.layout().revision_file) {
            PlaceState::Known(found) => found.revision,
            PlaceState::Absent => 0,
            other => panic!("{other:?}"),
        }
    }

    fn version_of(&self, id: &str) -> Option<String> {
        match receipt::read(&self.layout().receipts_dir, id) {
            ReceiptState::Valid(found) => Some(found.version),
            _ => None,
        }
    }

    fn bump(&self, transaction: Option<&str>) -> system::Bumped {
        system::bump(&self.layout(), &self.marker(), transaction).unwrap()
    }
}

#[test]
fn system_revision_bump_is_idempotent_per_transaction() {
    let machine = Machine::new();
    machine.package("a.clock", "1.0.0", "one");
    let first = machine.bump(Some("pid-100"));
    assert!(!first.skipped);
    assert_eq!(first.refreshed, ["a.clock"]);
    assert_eq!(machine.revision(), 1);
    assert_eq!(machine.version_of("a.clock").as_deref(), Some("1.0.0"));

    let again = machine.bump(Some("pid-100"));
    assert!(again.skipped);
    assert_eq!(machine.revision(), 1);

    machine.package("a.clock", "2.0.0", "two");
    let same_transaction = machine.bump(Some("pid-100"));
    assert!(same_transaction.skipped);
    assert_eq!(machine.version_of("a.clock").as_deref(), Some("1.0.0"));

    let next = machine.bump(Some("pid-101"));
    assert!(!next.skipped);
    assert_eq!(machine.revision(), 2);
    assert_eq!(machine.version_of("a.clock").as_deref(), Some("2.0.0"));
}

#[test]
fn bump_without_a_transaction_always_raises() {
    let machine = Machine::new();
    machine.package("a.clock", "1.0.0", "one");
    machine.bump(None);
    machine.bump(None);
    assert_eq!(machine.revision(), 2);
    assert!(!machine.marker().exists());
}

#[test]
fn receipts_follow_the_packages_in_any_order() {
    let machine = Machine::new();
    machine.package("b.sync", "1.0.0", "b");
    machine.package("a.clock", "1.0.0", "a");
    let done = machine.bump(Some("t1"));
    assert_eq!(done.refreshed, ["a.clock", "b.sync"]);
    fs::remove_dir_all(machine.layout().plugins_dir.join("a.clock")).unwrap();
    let done = machine.bump(Some("t2"));
    assert_eq!(done.removed, ["a.clock"]);
    assert!(done.refreshed.is_empty());
    assert_eq!(machine.version_of("a.clock"), None);
    assert_eq!(machine.version_of("b.sync").as_deref(), Some("1.0.0"));
    assert!(
        machine
            .layout()
            .receipts_dir
            .join("revision.json")
            .is_file()
    );
}

#[test]
fn a_directory_whose_manifest_does_not_read_gets_no_receipt() {
    let machine = Machine::new();
    let broken = machine.layout().plugins_dir.join("broken");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("manifest.json"), "{").unwrap();
    let done = machine.bump(Some("t1"));
    assert_eq!(done.unreadable, ["broken"]);
    assert_eq!(machine.version_of("broken"), None);
}

#[test]
fn dry_run_writes_nothing() {
    let machine = Machine::new();
    machine.package("a.clock", "1.0.0", "one");
    let planned = system::plan(&machine.layout(), &machine.marker(), Some("t1")).unwrap();
    assert_eq!(planned.refreshed, ["a.clock"]);
    assert!(!machine.layout().receipts_dir.exists());
    assert!(!machine.marker().exists());
}

#[test]
fn a_transaction_id_is_a_plain_word() {
    let machine = Machine::new();
    for bad in ["", "a b", "../x", &"x".repeat(200)] {
        assert!(
            system::bump(&machine.layout(), &machine.marker(), Some(bad)).is_err(),
            "{bad}"
        );
    }
}
