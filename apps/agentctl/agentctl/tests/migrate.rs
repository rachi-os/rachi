//! `agentctl migrate ccswitch` as a user runs it: the binary, with the data
//! of both programs in temporary folders and the plain test key.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use rachi_agent::{ErrorCatalog, ExitCode, testing};
use tempfile::TempDir;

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

fn setup() -> TempDir {
    let directory = TempDir::new().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ccswitch/data");
    copy_tree(&fixture, &directory.path().join("ccswitch/data"));
    directory
}

fn run(directory: &TempDir, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_agentctl"))
        .args(["migrate", "ccswitch", "--json"])
        .args(arguments)
        .env_clear()
        .env("HOME", directory.path())
        .env("AGENTCTL_HOME", directory.path().join("agentctl"))
        .env("CCSWITCH_HOME", directory.path().join("ccswitch"))
        .env("AGENTCTL_INSECURE_PLAIN_KEY", "1")
        .output()
        .unwrap()
}

fn catalog() -> ErrorCatalog {
    ErrorCatalog::core().with(agentctl_core::migrate::ERRORS)
}

#[test]
fn migrates_the_fixture_and_reports_without_secrets() {
    let directory = setup();
    let output = run(&directory, &[]);
    let report = testing::assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["key"], "stored");
    assert_eq!(report["active"]["name"], "home");
    let statuses: Vec<_> = report["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|account| {
            (
                account["name"].as_str().unwrap(),
                account["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        statuses,
        [
            ("home", "migrated"),
            ("old.one", "migrated"),
            ("work", "migrated")
        ]
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("sk-ant"));

    let again = testing::assert_json_ok(&run(&directory, &[]), ExitCode::Ok);
    assert_eq!(again["key"], "same");
    assert!(
        again["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|account| account["status"] == "unchanged")
    );
}

#[test]
fn a_dry_run_writes_nothing() {
    let directory = setup();
    let report = testing::assert_json_ok(&run(&directory, &["--dry-run"]), ExitCode::Ok);
    assert_eq!(report["dry_run"], true);
    assert!(!directory.path().join("agentctl").exists());
}

#[test]
fn a_missing_ccswitch_store_is_an_error_envelope() {
    let directory = TempDir::new().unwrap();
    let output = run(&directory, &[]);
    testing::assert_json_error(&output, &catalog(), "migrate.no_source");
}
