//! Parity with the Python `wall`, against the goldens of `tests/fixtures/make-goldens.sh`.
//! `list`, `gc --dry-run` and `library` goldens exist; their comparison waits for T13 (the modules are not ported).

mod common;

use rachi_agent::AgentError;
use rachi_wallpaper::releases::{Asset, ReleaseSource};
use rachi_wallpaper::sample::SourceHasher;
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
