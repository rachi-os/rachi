//! `rachi wallpaper repo verify` on a copy of the fixture repository of `rachi-wallpaper`, against the
//! goldens the Python `wall` wrote for it.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{catalog, clone_of_fixture};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::Value;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/rachi-wallpaper/tests/fixtures")
}

fn golden(name: &str) -> Value {
    let text = fs::read_to_string(fixtures().join("goldens").join(format!("{name}.json")))
        .expect("a golden");
    let golden: Value = serde_json::from_str(&text).expect("a golden is JSON");
    golden["output"].clone()
}

fn verify(clone: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "repo", "verify"])
        .args(arguments)
        .arg("--clone")
        .arg(clone)
        .env("LANG", "C")
        .env("LC_ALL", "C")
        .output()
        .expect("rachi starts")
}

#[test]
fn wallpaper_repo_verify_matches_wall() {
    let (_guard, clone) = clone_of_fixture();

    let json = verify(&clone, &["--licences", "--json"]);
    let document = assert_json_ok(&json, ExitCode::ProblemsFound);
    assert_eq!(document, golden("verify-licences"));

    let plain = verify(&clone, &["--licences"]);
    assert_eq!(plain.status.code(), Some(4));
    let printed = String::from_utf8(plain.stdout).expect("UTF-8");
    assert_eq!(
        Value::String(printed.trim_end().to_owned()),
        golden("verify-licences-text")
    );
}

#[test]
fn verify_json_snapshot() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(
        &verify(&clone, &["--licences", "--json"]),
        ExitCode::ProblemsFound,
    );
    insta::assert_json_snapshot!(document);
}

#[test]
fn verify_without_a_check_is_invalid_input() {
    let (_guard, clone) = clone_of_fixture();
    assert_json_error(&verify(&clone, &["--json"]), &catalog(), "input.invalid");
}

#[test]
fn releases_and_samples_wait_for_the_network_crate() {
    let (_guard, clone) = clone_of_fixture();
    for flags in [&["--releases"][..], &["--sample", "2"]] {
        let mut arguments = flags.to_vec();
        arguments.push("--json");
        let refusal = assert_json_error(&verify(&clone, &arguments), &catalog(), "net.unavailable");
        assert!(refusal.error.message.contains("rachi-wallpaper-net"));
    }
}

#[test]
fn an_unknown_store_is_invalid_input() {
    let (_guard, clone) = clone_of_fixture();
    assert_json_error(
        &verify(&clone, &["nowhere", "--licences", "--json"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn schema_wallpaper_is_one_document() {
    let output = Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["schema", "wallpaper"])
        .output()
        .expect("rachi starts");
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert!(document["commands"]["repo verify"].is_object());
    insta::assert_json_snapshot!("schema_wallpaper", document);
}

fn maint(clone: Option<&Path>, arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
    command.args(["wallpaper", "maint"]).args(arguments);
    if let Some(clone) = clone {
        command.arg("--clone").arg(clone);
    }
    command
        .arg("--json")
        .env("LANG", "C")
        .env("LC_ALL", "C")
        .output()
        .expect("rachi starts")
}

fn files_of(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for child in fs::read_dir(next).unwrap() {
            let path = child.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[test]
fn maint_gc_dry_run_changes_nothing() {
    let (_guard, clone) = clone_of_fixture();
    let before = files_of(&clone);
    let document = assert_json_ok(&maint(Some(&clone), &["gc", "--dry-run"]), ExitCode::Ok);
    assert_eq!(document["deleted"], false);
    assert!(!document["objects"].as_array().unwrap().is_empty());
    assert_eq!(files_of(&clone), before);
}

#[test]
fn maint_outside_clone_refused_code_2() {
    let guard = tempfile::tempdir().unwrap();
    assert_json_error(
        &maint(Some(guard.path()), &["inbox"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn maint_inbox_lists_the_fixture_entries() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(&maint(Some(&clone), &["inbox"]), ExitCode::Ok);
    assert_eq!(document["entries"].as_array().unwrap().len(), 3);
}

#[test]
fn maint_reject_moves_an_entry_and_records_it() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(
        &maint(
            Some(&clone),
            &["reject", "city-001", "ghost", "--reason", "no"],
        ),
        ExitCode::Ok,
    );
    assert_eq!(document["rejected"][0], "fixture/city-001");
    assert_eq!(document["unknown"][0], "ghost");
    assert!(
        clone
            .join("local/rejected/fixture/city-001/meta.json")
            .is_file()
    );
    let records: Value =
        serde_json::from_str(&fs::read_to_string(clone.join("local/rejected.json")).unwrap())
            .unwrap();
    assert_eq!(records[0]["reason"], "no");
    let stamp = records[0]["rejected_at"].as_str().unwrap();
    assert_eq!(stamp.len(), 20);
    assert!(stamp.ends_with('Z'));
}

#[test]
fn maint_reject_without_names_is_invalid_input() {
    let (_guard, clone) = clone_of_fixture();
    assert_json_error(
        &maint(Some(&clone), &["reject"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn maint_review_writes_the_page() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(&maint(Some(&clone), &["review"]), ExitCode::Ok);
    assert_eq!(document["images"], 3);
    assert!(clone.join("local/review.html").is_file());
}
