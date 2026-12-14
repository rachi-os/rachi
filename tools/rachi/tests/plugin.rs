//! `rachi plugin *` through the binary: the installed plugins of the sandbox's home.

mod common;

use common::plugin::{BAR_WIDGET, SERVICE};
use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::Value;

fn plugins(report: &Value) -> Vec<(String, String)> {
    report["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["id"].as_str().unwrap().to_owned(),
                entry["status"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn list_with_nothing_installed_is_empty() {
    let sandbox = Sandbox::new();
    let report = assert_json_ok(&sandbox.rachi(&["plugin", "list"]), ExitCode::Ok);
    insta::assert_json_snapshot!("list_empty", report);
}

#[test]
fn list_shows_the_version_of_the_receipt_and_the_state() {
    let sandbox = Sandbox::new();
    sandbox.enabled_shell("rachi", &["shell.bar", "shell.slots", "shell.qml_host"]);
    sandbox.install_plugin("a.clock", BAR_WIDGET, "1.2.0");
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    let report = assert_json_ok(&sandbox.rachi(&["plugin", "list"]), ExitCode::Ok);
    insta::assert_json_snapshot!("list_installed", report);
}

#[test]
fn list_marks_unknown_directory() {
    let sandbox = Sandbox::new();
    sandbox.plugin_directory("stray", SERVICE);
    sandbox.install_plugin("broken", SERVICE, "1.0.0");
    std::fs::write(sandbox.plugin_receipt("broken"), "{").unwrap();
    sandbox.install_plugin("fine", SERVICE, "1.0.0");
    let report = assert_json_ok(&sandbox.rachi(&["plugin", "list"]), ExitCode::Ok);
    insta::assert_json_snapshot!("list_unknown", report);
    assert_eq!(
        plugins(&report),
        [
            ("broken".to_owned(), "unknown".to_owned()),
            ("fine".to_owned(), "ready".to_owned()),
            ("stray".to_owned(), "unknown".to_owned()),
        ]
    );
}

#[test]
fn list_marks_a_changed_file_and_an_incompatible_plugin() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("changed", SERVICE, "1.0.0");
    std::fs::write(
        sandbox.user_plugin_dir("changed").join("Widget.qml"),
        "Item { x: 1 }\n",
    )
    .unwrap();
    sandbox.install_plugin("needs.bar", BAR_WIDGET, "1.0.0");
    let report = assert_json_ok(&sandbox.rachi(&["plugin", "list"]), ExitCode::Ok);
    insta::assert_json_snapshot!("list_changed_and_incompatible", report);
}

#[test]
fn enable_records_the_state_and_raises_the_revision() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "enable", "b.sync"]),
        ExitCode::Ok,
    );
    insta::assert_json_snapshot!("enable", report);
    assert!(
        std::fs::read_to_string(sandbox.plugin_enabled_file())
            .unwrap()
            .contains("b.sync")
    );
    assert!(sandbox.plugin_revision_file().exists());
    let listed = assert_json_ok(&sandbox.rachi(&["plugin", "list"]), ExitCode::Ok);
    assert_eq!(listed["plugins"][0]["enabled"], true);
}

#[test]
fn enable_twice_changes_nothing_the_second_time() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    sandbox.rachi(&["plugin", "enable", "b.sync"]);
    let again = assert_json_ok(
        &sandbox.rachi(&["plugin", "enable", "b.sync"]),
        ExitCode::Ok,
    );
    assert_eq!(again["changed"], false);
    assert_eq!(again["revision"], Value::Null);
}

#[test]
fn disable_removes_it_and_raises_the_revision() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    sandbox.rachi(&["plugin", "enable", "b.sync"]);
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "disable", "b.sync"]),
        ExitCode::Ok,
    );
    insta::assert_json_snapshot!("disable", report);
}

#[test]
fn enable_incompatible_is_code_6() {
    let sandbox = Sandbox::new();
    sandbox.enabled_shell("other", &["shell.lock"]);
    sandbox.install_plugin("a.clock", BAR_WIDGET, "1.2.0");
    let output = sandbox.rachi(&["plugin", "enable", "a.clock"]);
    let envelope = assert_json_error(&output, &catalog(), "module.unsupported");
    assert_eq!(envelope.error.code, ExitCode::Unsupported);
    assert_eq!(envelope.error.details["module"], "shell.other");
    assert_eq!(envelope.error.details["cap"], "shell.slots");
    assert!(!sandbox.plugin_enabled_file().exists());
    assert!(!sandbox.plugin_revision_file().exists());
}

#[test]
fn enable_an_unknown_directory_is_refused() {
    let sandbox = Sandbox::new();
    sandbox.plugin_directory("stray", SERVICE);
    let output = sandbox.rachi(&["plugin", "enable", "stray"]);
    let envelope = assert_json_error(&output, &catalog(), "plugin.not_loadable");
    assert_eq!(envelope.error.code, ExitCode::Failure);
}

#[test]
fn enable_what_is_not_installed_is_code_2() {
    let sandbox = Sandbox::new();
    let output = sandbox.rachi(&["plugin", "enable", "ghost"]);
    let envelope = assert_json_error(&output, &catalog(), "plugin.not_installed");
    assert_eq!(envelope.error.code, ExitCode::InvalidInput);
    assert_json_error(
        &sandbox.rachi(&["plugin", "disable", "ghost"]),
        &catalog(),
        "plugin.not_installed",
    );
}

#[test]
fn validate_a_directory_reports_findings_as_code_4() {
    let sandbox = Sandbox::new();
    sandbox.plugin_directory("a.clock", BAR_WIDGET);
    let directory = sandbox.user_plugin_dir("a.clock");
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", directory.to_str().unwrap()]),
        ExitCode::ProblemsFound,
    );
    assert_eq!(report["ok"], false);
    sandbox.plugin_directory("b.sync", SERVICE);
    let directory = sandbox.user_plugin_dir("b.sync");
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", directory.to_str().unwrap()]),
        ExitCode::Ok,
    );
    assert_eq!(report["ok"], true);
}

#[test]
fn validate_installed_finds_a_changed_byte() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", "--installed"]),
        ExitCode::Ok,
    );
    std::fs::write(
        sandbox.user_plugin_dir("b.sync").join("Widget.qml"),
        "Item { x: 1 }\n",
    )
    .unwrap();
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", "--installed"]),
        ExitCode::ProblemsFound,
    );
    insta::assert_json_snapshot!("validate_installed_changed", report);
}

#[test]
fn validate_needs_a_target_and_a_readable_one() {
    let sandbox = Sandbox::new();
    assert_json_error(
        &sandbox.rachi(&["plugin", "validate"]),
        &catalog(),
        "input.invalid",
    );
    assert_json_error(
        &sandbox.rachi(&["plugin", "validate", "/nowhere/at/all"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn doctor_reports_the_plugin_layer() {
    let sandbox = Sandbox::new();
    sandbox.enabled_shell("other", &["shell.lock"]);
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    sandbox.plugin_directory("stray", SERVICE);
    sandbox.install_plugin("changed", SERVICE, "1.0.0");
    std::fs::write(sandbox.user_plugin_dir("changed").join("Widget.qml"), "x\n").unwrap();
    sandbox.install_plugin("a.clock", BAR_WIDGET, "1.2.0");
    std::fs::create_dir_all(sandbox.plugin_revision_file().parent().unwrap()).unwrap();
    std::fs::write(sandbox.plugin_revision_file(), "{").unwrap();
    std::fs::write(
        sandbox.plugin_enabled_file(),
        r#"{"schemaVersion":1,"enabled":["a.clock"]}"#,
    )
    .unwrap();
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    let mut found: Vec<&str> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|finding| finding["id"].as_str())
        .filter(|id| id.starts_with("plugin."))
        .collect();
    found.sort_unstable();
    assert_eq!(
        found,
        [
            "plugin.directory_without_receipt",
            "plugin.incompatible_with_shell",
            "plugin.place_unknown",
            "plugin.receipt_hash_mismatch",
        ]
    );
}

#[test]
fn schema_plugin_is_stable() {
    let sandbox = Sandbox::new();
    let report = assert_json_ok(&sandbox.rachi(&["schema", "plugin"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_plugin", report);
}

#[test]
fn enable_dry_run_writes_nothing() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "enable", "b.sync", "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["changed"], true);
    assert_eq!(report["revision"], 1);
    assert!(!sandbox.plugin_enabled_file().exists());
    assert!(!sandbox.plugin_revision_file().exists());
}

#[test]
fn disable_dry_run_writes_nothing() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    sandbox.rachi(&["plugin", "enable", "b.sync"]);
    let enabled = std::fs::read(sandbox.plugin_enabled_file()).unwrap();
    let revision = std::fs::read(sandbox.plugin_revision_file()).unwrap();
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "disable", "b.sync", "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(report["changed"], true);
    assert_eq!(report["revision"], 2);
    assert_eq!(
        std::fs::read(sandbox.plugin_enabled_file()).unwrap(),
        enabled
    );
    assert_eq!(
        std::fs::read(sandbox.plugin_revision_file()).unwrap(),
        revision
    );
}

#[test]
fn enable_dry_run_keeps_the_refusals() {
    let sandbox = Sandbox::new();
    sandbox.enabled_shell("other", &["shell.lock"]);
    sandbox.install_plugin("a.clock", BAR_WIDGET, "1.2.0");
    assert_json_error(
        &sandbox.rachi(&["plugin", "enable", "a.clock", "--dry-run"]),
        &catalog(),
        "module.unsupported",
    );
    assert_json_error(
        &sandbox.rachi(&["plugin", "enable", "ghost", "--dry-run"]),
        &catalog(),
        "plugin.not_installed",
    );
}
