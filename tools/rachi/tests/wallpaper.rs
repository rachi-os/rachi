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
