//! The receipt of an installed plugin and `validate --installed` (05.3). Temp directories only.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use rachi_plugin::installed::{check_installed, scan};
use rachi_plugin::receipt::{self, Receipt, ReceiptState, SCHEMA_VERSION};

const MANIFEST: &str =
    r#"{"schemaVersion":1,"id":"a.b","version":"9.9.9","api":"1","kinds":["service"]}"#;

struct Fixture {
    _root: tempfile::TempDir,
    plugins: PathBuf,
    receipts: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let plugins = root.path().join("plugins");
        let receipts = root.path().join("receipts");
        fs::create_dir_all(plugins.join("a.b")).unwrap();
        fs::create_dir_all(&receipts).unwrap();
        fs::write(plugins.join("a.b/manifest.json"), MANIFEST).unwrap();
        fs::write(plugins.join("a.b/Widget.qml"), "Item {}\n").unwrap();
        Self {
            _root: root,
            plugins,
            receipts,
        }
    }

    fn dir(&self) -> PathBuf {
        self.plugins.join("a.b")
    }

    fn install(&self, version: &str) {
        let receipt =
            Receipt::of_directory("a.b", version, &self.dir(), vec!["bar-widget".into()]).unwrap();
        receipt::write(&self.receipts, &receipt).unwrap();
    }

    fn receipt_path(&self) -> PathBuf {
        receipt::path_of(&self.receipts, "a.b")
    }
}

fn ids(findings: &[rachi_plugin::validate::Finding]) -> Vec<String> {
    findings.iter().map(|finding| finding.id.name()).collect()
}

fn state(fixture: &Fixture) -> ReceiptState {
    receipt::read(&fixture.receipts, "a.b")
}

#[test]
fn receipt_round_trips_and_checks_clean() {
    let fixture = Fixture::new();
    fixture.install("1.2.0");
    let ReceiptState::Valid(receipt) = state(&fixture) else {
        panic!("a valid receipt")
    };
    assert_eq!(receipt.schema_version, SCHEMA_VERSION);
    assert_eq!(receipt.files.len(), 2);
    assert_eq!(receipt.components, ["bar-widget"]);
    assert!(check_installed(&fixture.dir(), &receipt).is_empty());
}

#[test]
fn receipt_corrupt_json_is_unknown() {
    let fixture = Fixture::new();
    fs::write(fixture.receipt_path(), "{ not json").unwrap();
    assert!(matches!(state(&fixture), ReceiptState::Unknown(_)));
    let outcome = scan(&fixture.plugins, &fixture.receipts);
    assert!(outcome.loaded.is_empty());
    assert_eq!(ids(&outcome.findings), ["plugin.receipt_unknown"]);
}

#[test]
fn receipt_missing_field_is_unknown() {
    let fixture = Fixture::new();
    fs::write(
        fixture.receipt_path(),
        r#"{"schemaVersion":1,"id":"a.b","version":"1","components":[]}"#,
    )
    .unwrap();
    assert!(matches!(state(&fixture), ReceiptState::Unknown(_)));
    assert!(scan(&fixture.plugins, &fixture.receipts).loaded.is_empty());
}

#[test]
fn receipt_newer_schema_is_unknown() {
    let fixture = Fixture::new();
    let newer = SCHEMA_VERSION + 1;
    fs::write(
        fixture.receipt_path(),
        format!(r#"{{"schemaVersion":{newer},"something":"new"}}"#),
    )
    .unwrap();
    assert!(matches!(state(&fixture), ReceiptState::Unknown(_)));
    let outcome = scan(&fixture.plugins, &fixture.receipts);
    assert!(outcome.loaded.is_empty());
    assert_eq!(ids(&outcome.findings), ["plugin.receipt_unknown"]);
}

fn valid_receipt(fixture: &Fixture) -> Receipt {
    fixture.install("1.0.0");
    let ReceiptState::Valid(receipt) = state(fixture) else {
        panic!("a valid receipt")
    };
    receipt
}

#[test]
fn tampered_byte_is_a_finding() {
    let fixture = Fixture::new();
    let receipt = valid_receipt(&fixture);
    fs::write(fixture.dir().join("Widget.qml"), "Item {!}\n").unwrap();
    let findings = check_installed(&fixture.dir(), &receipt);
    assert_eq!(ids(&findings), ["plugin.receipt_hash_mismatch"]);
    assert!(findings[0].evidence.contains("Widget.qml"));
}

#[test]
fn changed_mode_is_a_finding() {
    let fixture = Fixture::new();
    let receipt = valid_receipt(&fixture);
    let file = fixture.dir().join("Widget.qml");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    let findings = check_installed(&fixture.dir(), &receipt);
    assert_eq!(ids(&findings), ["plugin.receipt_mode_changed"]);
}

#[test]
fn missing_and_extra_files_are_findings() {
    let fixture = Fixture::new();
    let receipt = valid_receipt(&fixture);
    fs::remove_file(fixture.dir().join("Widget.qml")).unwrap();
    fs::write(fixture.dir().join("extra.qml"), "x").unwrap();
    let findings = check_installed(&fixture.dir(), &receipt);
    assert_eq!(
        ids(&findings),
        ["plugin.receipt_file_missing", "plugin.receipt_file_extra"]
    );
}

#[test]
fn version_comes_from_receipt_not_manifest() {
    let fixture = Fixture::new();
    fixture.install("1.2.0");
    let outcome = scan(&fixture.plugins, &fixture.receipts);
    assert!(outcome.findings.is_empty());
    assert_eq!(outcome.loaded.len(), 1);
    assert_eq!(outcome.loaded[0].version, "1.2.0");
    assert_eq!(outcome.loaded[0].manifest.version, "9.9.9");
}

#[test]
fn directory_without_receipt_is_not_loaded() {
    let fixture = Fixture::new();
    let outcome = scan(&fixture.plugins, &fixture.receipts);
    assert!(outcome.loaded.is_empty());
    assert_eq!(ids(&outcome.findings), ["plugin.directory_without_receipt"]);
}

#[test]
fn inspect_tells_an_unknown_directory_from_a_changed_one() {
    use rachi_plugin::installed::{Inspected, inspect};
    let fixture = Fixture::new();
    let Inspected::LeftOut { receipt, .. } = inspect(&fixture.dir(), &fixture.receipts) else {
        panic!("no receipt, left out")
    };
    assert!(!receipt);
    fixture.install("1.0.0");
    assert!(matches!(
        inspect(&fixture.dir(), &fixture.receipts),
        Inspected::Plugin(_)
    ));
    fs::write(fixture.dir().join("Widget.qml"), "Item { x: 1 }\n").unwrap();
    let Inspected::LeftOut {
        receipt, findings, ..
    } = inspect(&fixture.dir(), &fixture.receipts)
    else {
        panic!("changed, left out")
    };
    assert!(receipt);
    assert_eq!(ids(&findings), ["plugin.receipt_hash_mismatch"]);
}
