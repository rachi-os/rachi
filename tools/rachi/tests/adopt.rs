//! `rachi adopt`: the plan it prints, and that `--dry-run` changes nothing.

mod common;

use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};

#[test]
fn the_plan_of_an_arch_machine_lists_packages_steps_and_guarantees() {
    let sandbox = Sandbox::new();
    sandbox.an_arch_machine();
    let plan = assert_json_ok(&sandbox.rachi(&["adopt", "--dry-run"]), ExitCode::Ok);
    assert_eq!(plan["outcome"], "plan");
    assert!(
        plan["packages_to_add"]
            .as_array()
            .unwrap()
            .iter()
            .any(|package| package == "niri")
    );
    assert_eq!(plan["snapshot"], "our_btrfs");
    assert_eq!(plan["guarantees"].as_array().unwrap().len(), 5);
    assert_eq!(
        plan["steps"].as_array().unwrap().last().unwrap()["step"],
        "write_install_toml"
    );
}

#[test]
fn the_plan_is_text_for_a_person_without_json() {
    let sandbox = Sandbox::new();
    sandbox.an_arch_machine();
    let output = sandbox.rachi_plain(&["adopt", "--dry-run"]);
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).unwrap();
    for part in [
        "packages to install:",
        "steps:",
        "guarantees:",
        "holds",
        "does not hold",
    ] {
        assert!(text.contains(part), "`{part}` is not in:\n{text}");
    }
}

#[test]
fn a_refusal_without_json_goes_to_stderr_with_its_id() {
    let sandbox = Sandbox::new();
    sandbox.a_machine_with_id("nixos");
    let output = sandbox.rachi_plain(&["adopt", "--dry-run"]);
    assert_eq!(output.status.code(), Some(6));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("[adopt.nixos]"));
}

#[test]
fn dry_run_changes_nothing_on_the_system() {
    let sandbox = Sandbox::new();
    sandbox.an_arch_machine();
    let before = sandbox.files();
    for arguments in [&["adopt", "--dry-run"][..], &["adopt", "--undo"]] {
        sandbox.rachi(arguments);
    }
    assert_eq!(sandbox.files(), before);
}

#[test]
fn a_refused_dry_run_changes_nothing_either() {
    let sandbox = Sandbox::new();
    sandbox.a_machine_with_id("nixos");
    let before = sandbox.files();
    sandbox.rachi(&["adopt", "--dry-run"]);
    assert_eq!(sandbox.files(), before);
}

#[test]
fn schema_adopt_snapshot() {
    let sandbox = Sandbox::new();
    let schema = assert_json_ok(&sandbox.rachi(&["schema", "adopt"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_adopt", schema);
}

#[test]
fn applying_in_the_sandbox_stops_at_the_first_command_and_keeps_the_record() {
    let sandbox = Sandbox::new();
    sandbox.an_arch_machine();
    let output = sandbox.rachi(&["adopt"]);
    let error = assert_json_error(&output, &catalog(), "adopt.step_failed").error;
    assert_eq!(error.details["step"], "install_packages");
    let record = error.details["record"].as_str().unwrap();
    let journal = std::fs::read_to_string(format!("{record}/journal.jsonl")).unwrap();
    assert!(journal.contains("\"step\":\"install_packages\",\"state\":\"failed\""));
    assert!(!sandbox.root().join("etc/rachi/install.toml").exists());
}

#[test]
fn a_second_apply_over_an_unfinished_one_is_refused_with_the_record() {
    let sandbox = Sandbox::new();
    sandbox.an_arch_machine();
    sandbox.rachi(&["adopt"]);
    let before = sandbox.files();
    let output = sandbox.rachi(&["adopt"]);
    let error = assert_json_error(&output, &catalog(), "adopt.interrupted").error;
    assert!(
        error.details["record"]
            .as_str()
            .unwrap()
            .contains("var/lib/rachi/adopt/")
    );
    assert_eq!(sandbox.files(), before);
}

#[test]
fn undo_without_a_record_says_so_and_changes_nothing() {
    let sandbox = Sandbox::new();
    sandbox.an_arch_machine();
    let before = sandbox.files();
    let output = sandbox.rachi(&["adopt", "--undo"]);
    assert_json_error(&output, &catalog(), "adopt.no_record");
    assert_eq!(sandbox.files(), before);
}

#[test]
fn undo_takes_back_a_run_that_stopped_and_journals_itself() {
    let sandbox = Sandbox::new();
    sandbox.an_arch_machine();
    sandbox.rachi(&["adopt"]);
    let undone = assert_json_ok(&sandbox.rachi(&["adopt", "--undo"]), ExitCode::Ok);
    assert_eq!(undone["method"], "record");
    assert_eq!(undone["reboot_required"], false);
    let record = undone["record"].as_str().unwrap();
    let journal = std::fs::read_to_string(format!("{record}/journal.jsonl")).unwrap();
    assert!(journal.contains("\"step\":\"undo\",\"state\":\"done\""));
}
