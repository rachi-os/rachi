//! Parity with the Python `wall`, against the goldens of `tests/fixtures/make-goldens.sh`.

mod common;

use rachi_agent::AgentError;
use rachi_wallpaper::entries::list_json;
use rachi_wallpaper::library::rebuild;
use rachi_wallpaper::releases::{Asset, ReleaseSource};
use rachi_wallpaper::sample::SourceHasher;
use rachi_wallpaper::sets::gc;
use rachi_wallpaper::stores::get_store;
use rachi_wallpaper::{Checks, run_verify};
use serde_json::{Value, json};

struct Offline;

impl ReleaseSource for Offline {
    fn assets(&self, _tag: &str) -> Result<Option<Vec<Asset>>, AgentError> {
        unreachable!("no release is read in these tests")
    }
}

impl SourceHasher for Offline {
    fn sha256_of_source(&self, _source: &str) -> Result<String, AgentError> {
        unreachable!("no source is read in these tests")
    }
}

fn licences_report() -> (rachi_agent::ExitCode, rachi_wallpaper::VerifyReport) {
    let (_guard, root) = common::fixture_repo();
    let store = get_store(&root, None).expect("the fixture store");
    let checks = Checks {
        licences: true,
        ..Checks::default()
    };
    let report = run_verify(&root, &store, checks, &Offline, &Offline).expect("verify runs");
    (report.exit_code(), report)
}

#[test]
fn golden_matches_python_verify_licences() {
    let (code, report) = licences_report();
    let output: Value = serde_json::from_str(&report.to_json()).unwrap();
    common::golden_matches_python("verify-licences", code, &output);
}

#[test]
fn golden_matches_python_verify_licences_text() {
    let (code, report) = licences_report();
    common::golden_matches_python("verify-licences-text", code, &json!(report.to_text()));
}

#[test]
fn goldens_are_all_present() {
    for name in [
        "verify-licences",
        "verify-licences-text",
        "list",
        "gc-dry-run",
        "library",
    ] {
        let golden = common::golden(name);
        assert!(
            golden.output.is_object() || golden.output.is_string(),
            "{name}"
        );
    }
}

/// The golden has `<root>` where Python had its temporary folder.
fn with_placeholder_root(value: &Value, root: &std::path::Path) -> Value {
    serde_json::from_str(
        &value
            .to_string()
            .replace(&root.display().to_string(), "<root>"),
    )
    .expect("still JSON")
}

#[test]
fn list_matches_python() {
    let (_guard, root) = common::fixture_repo();
    common::golden_matches_python("list", rachi_agent::ExitCode::Ok, &list_json(&root));
}

#[test]
fn gc_dry_run_matches_python() {
    let (_guard, root) = common::fixture_repo();
    let report = gc(&root, true).expect("gc dry run");
    let output = serde_json::to_value(report).unwrap();
    common::golden_matches_python("gc-dry-run", rachi_agent::ExitCode::Ok, &output);
    assert!(
        root.join("local/objects/e0").is_dir(),
        "nothing was deleted"
    );
}

#[test]
fn library_matches_python() {
    let (_guard, root) = common::fixture_repo();
    let report = rebuild(&root).expect("library rebuild");
    let output = with_placeholder_root(&serde_json::to_value(report).unwrap(), &root);
    common::golden_matches_python("library", rachi_agent::ExitCode::Ok, &output);
}
