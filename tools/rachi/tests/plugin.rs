//! `rachi plugin *` through the binary: the installed plugins of the sandbox's home.

mod common;

use common::plugin::{BAR_WIDGET, SERVICE};
use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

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
fn a_denied_right_is_a_doctor_finding_once_per_plugin_and_right() {
    let sandbox = Sandbox::new();
    let journal = sandbox
        .plugin_revision_file()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("plugin-denials.json");
    let denial = |right: &str| json!({"plugin": "a.clock", "right": right, "at": 1});
    let text = json!({"schemaVersion": 1, "denials": [
        denial("ipc:wm.window_action"), denial("ipc:wm.window_action"), denial("ipc:wm.focus"),
    ]});
    std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
    std::fs::write(&journal, text.to_string()).unwrap();
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    let evidence: Vec<&str> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["id"] == "plugin.permission_denied")
        .filter_map(|finding| finding["evidence"].as_str())
        .collect();
    assert_eq!(
        evidence,
        [
            "a.clock was denied ipc:wm.window_action (2 times in the journal)",
            "a.clock was denied ipc:wm.focus (1 times in the journal)",
        ]
    );
}

/// The refusals of system daemons lie under the system's state, one file per uid (ADR-0066): the
/// doctor shows them next to the ones of the user's own daemons, and only those of its own user.
#[test]
fn a_denial_of_a_system_daemon_is_a_doctor_finding_too() {
    let sandbox = Sandbox::new();
    let own: u32 = common::USER_UID.parse().unwrap();
    let denial = |plugin: &str, right: &str| json!({"plugin": plugin, "right": right, "at": 1});
    let file =
        |denials: serde_json::Value| json!({"schemaVersion": 1, "denials": denials}).to_string();
    let user_journal = sandbox
        .plugin_revision_file()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("plugin-denials.json");
    std::fs::create_dir_all(user_journal.parent().unwrap()).unwrap();
    std::fs::write(
        &user_journal,
        file(json!([denial("a.clock", "ipc:wm.focus")])),
    )
    .unwrap();
    let system = sandbox.root().join("var/lib/rachi/plugin-denials");
    std::fs::create_dir_all(&system).unwrap();
    let configure = "polkit:org.rachi.input.configure";
    std::fs::write(
        system.join(format!("{own}.json")),
        file(json!([
            denial("a.clock", configure),
            denial("a.clock", configure)
        ])),
    )
    .unwrap();
    std::fs::write(
        system.join(format!("{}.json", own + 1)),
        file(json!([denial(
            "somebody.else",
            "polkit:org.rachi.pkg.system"
        )])),
    )
    .unwrap();
    let report = assert_json_ok(
        &sandbox.rachi_as(common::USER_UID, &["doctor"]),
        ExitCode::ProblemsFound,
    );
    let evidence: Vec<&str> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["id"] == "plugin.permission_denied")
        .filter_map(|finding| finding["evidence"].as_str())
        .collect();
    assert_eq!(
        evidence,
        [
            "a.clock was denied ipc:wm.focus (1 times in the journal)",
            "a.clock was denied polkit:org.rachi.input.configure (2 times in the journal)",
        ]
    );
}

#[test]
fn leftovers_are_a_doctor_finding() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("b.sync", SERVICE, "0.3.1");
    let plugins = sandbox
        .user_plugin_dir("b.sync")
        .parent()
        .unwrap()
        .to_owned();
    let receipts = sandbox
        .plugin_receipt("b.sync")
        .parent()
        .unwrap()
        .to_owned();
    std::fs::create_dir(plugins.join(".b.sync.staging")).unwrap();
    std::fs::create_dir(plugins.join(".b.sync.previous")).unwrap();
    std::fs::write(receipts.join(".b.sync.previous.json"), "{}").unwrap();
    std::fs::write(receipts.join(".b.sync.change-journal.json"), "{}").unwrap();
    let report = assert_json_ok(&sandbox.rachi(&["doctor"]), ExitCode::ProblemsFound);
    let findings: Vec<(&str, &str)> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| {
            finding["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("plugin."))
        })
        .map(|finding| {
            (
                finding["id"].as_str().unwrap(),
                finding["evidence"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert!(
        findings
            .iter()
            .any(|(id, evidence)| *id == "plugin.leftover" && evidence.contains(".b.sync.staging"))
    );
    assert!(
        findings
            .iter()
            .any(|(id, evidence)| *id == "plugin.journal_pending" && evidence.contains("b.sync"))
    );
    let journal = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["id"] == "plugin.journal_pending")
        .unwrap();
    assert_eq!(journal["fix"]["command"], "rachi plugin recover b.sync");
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

fn path_arg(path: &std::path::Path) -> String {
    path.to_str().unwrap().to_owned()
}

fn tree_of(directory: &std::path::Path) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let mut found = Vec::new();
    let mut pending = vec![directory.to_owned()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
                let relative = path.strip_prefix(directory).unwrap().display();
                found.push(format!("{mode:o} {relative}"));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn plugin_new_then_validate_is_clean() {
    let sandbox = Sandbox::new();
    let target = sandbox.home().join("a.clock");
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "new", "a.clock", "--dir", &path_arg(&target)]),
        ExitCode::Ok,
    );
    assert_eq!(report["dry_run"], false);
    insta::assert_json_snapshot!("new_tree", tree_of(&target));
    let validated = assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", &path_arg(&target)]),
        ExitCode::Ok,
    );
    assert_eq!(validated["ok"], true);
    assert_eq!(validated["findings"].as_array().unwrap().len(), 0);
}

#[test]
fn new_dry_run_writes_nothing_and_a_full_directory_is_refused() {
    let sandbox = Sandbox::new();
    let target = sandbox.home().join("a.clock");
    let report = assert_json_ok(
        &sandbox.rachi(&[
            "plugin",
            "new",
            "a.clock",
            "--dir",
            &path_arg(&target),
            "--dry-run",
        ]),
        ExitCode::Ok,
    );
    assert_eq!(report["files"].as_array().unwrap().len(), 6);
    assert!(!target.exists());
    sandbox.rachi(&["plugin", "new", "a.clock", "--dir", &path_arg(&target)]);
    let output = sandbox.rachi(&["plugin", "new", "a.clock", "--dir", &path_arg(&target)]);
    let envelope = assert_json_error(&output, &catalog(), "plugin.target_not_empty");
    assert_eq!(envelope.error.code, ExitCode::InvalidInput);
}

#[test]
fn a_scaffolded_plugin_installs_from_our_packages() {
    let sandbox = Sandbox::new();
    let target = sandbox.package_dir("a.clock");
    sandbox.rachi(&["plugin", "new", "a.clock", "--dir", &path_arg(&target)]);
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "install", &path_arg(&target)]),
        ExitCode::Ok,
    );
    assert_eq!(report["version"], "0.1.0");
}

#[test]
fn install_foreign_source_is_refused() {
    let sandbox = Sandbox::new();
    sandbox.plugin_directory("elsewhere", SERVICE);
    let foreign = [
        sandbox.user_plugin_dir("elsewhere"),
        sandbox.root().join("nowhere"),
        sandbox.root().join("usr/share/rachi/plugin-packages"),
    ];
    for source in foreign {
        let output = sandbox.rachi(&["plugin", "install", &path_arg(&source)]);
        let envelope = assert_json_error(&output, &catalog(), "plugin.source_foreign");
        assert_eq!(envelope.error.code, ExitCode::InvalidInput);
        assert_eq!(envelope.error.details["source"], path_arg(&source));
    }
    assert!(!sandbox.plugin_revision_file().exists());
    let output = sandbox.rachi(&["plugin", "update", "/nowhere"]);
    assert_json_error(&output, &catalog(), "plugin.source_foreign");
}

#[test]
fn install_writes_files_receipt_and_revision_and_enables_nothing() {
    let sandbox = Sandbox::new();
    sandbox.package_plugin("a.clock", "1.0.0", "one");
    let source = path_arg(&sandbox.package_dir("a.clock"));
    let planned = assert_json_ok(
        &sandbox.rachi(&["plugin", "install", &source, "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(planned["revision"], 1);
    assert!(!sandbox.user_plugin_dir("a.clock").exists());
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "install", &source]),
        ExitCode::Ok,
    );
    insta::assert_json_snapshot!("install", report);
    assert!(sandbox.plugin_receipt("a.clock").exists());
    assert!(!sandbox.plugin_enabled_file().exists());
    let listed = assert_json_ok(&sandbox.rachi(&["plugin", "list"]), ExitCode::Ok);
    assert_eq!(
        plugins(&listed),
        [("a.clock".to_owned(), "ready".to_owned())]
    );
    let validated = assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", "--installed"]),
        ExitCode::Ok,
    );
    assert_eq!(validated["ok"], true);
}

#[test]
fn install_twice_is_refused() {
    let sandbox = Sandbox::new();
    sandbox.package_plugin("a.clock", "1.0.0", "one");
    sandbox.install_package("a.clock");
    let source = path_arg(&sandbox.package_dir("a.clock"));
    let output = sandbox.rachi(&["plugin", "install", &source]);
    let envelope = assert_json_error(&output, &catalog(), "plugin.already_installed");
    assert_eq!(envelope.error.code, ExitCode::Failure);
}

#[test]
fn update_then_rollback_then_uninstall_walk_the_versions() {
    let sandbox = Sandbox::new();
    sandbox.package_plugin("a.clock", "1.0.0", "one");
    sandbox.install_package("a.clock");
    sandbox.package_plugin("a.clock", "2.0.0", "two");
    let source = path_arg(&sandbox.package_dir("a.clock"));
    let updated = assert_json_ok(&sandbox.rachi(&["plugin", "update", &source]), ExitCode::Ok);
    insta::assert_json_snapshot!("update", updated);
    let qml = sandbox.user_plugin_dir("a.clock").join("Widget.qml");
    assert_eq!(std::fs::read_to_string(&qml).unwrap(), "two");
    let again = assert_json_ok(&sandbox.rachi(&["plugin", "update", &source]), ExitCode::Ok);
    assert_eq!(again["changed"], false);
    let planned = assert_json_ok(
        &sandbox.rachi(&["plugin", "rollback", "a.clock", "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(planned["version"], "1.0.0");
    assert_eq!(std::fs::read_to_string(&qml).unwrap(), "two");
    let back = assert_json_ok(
        &sandbox.rachi(&["plugin", "rollback", "a.clock"]),
        ExitCode::Ok,
    );
    insta::assert_json_snapshot!("rollback", back);
    assert_eq!(std::fs::read_to_string(&qml).unwrap(), "one");
    sandbox.rachi(&["plugin", "enable", "a.clock"]);
    let gone = assert_json_ok(
        &sandbox.rachi(&["plugin", "uninstall", "a.clock"]),
        ExitCode::Ok,
    );
    insta::assert_json_snapshot!("uninstall", gone);
    assert!(!sandbox.user_plugin_dir("a.clock").exists());
    assert!(!sandbox.plugin_receipt("a.clock").exists());
    assert!(
        !std::fs::read_to_string(sandbox.plugin_enabled_file())
            .unwrap()
            .contains("a.clock")
    );
}

#[test]
fn refusals_of_update_rollback_and_uninstall() {
    let sandbox = Sandbox::new();
    sandbox.package_plugin("a.clock", "1.0.0", "one");
    let source = path_arg(&sandbox.package_dir("a.clock"));
    let output = sandbox.rachi(&["plugin", "update", &source]);
    assert_json_error(&output, &catalog(), "plugin.not_installed");
    sandbox.install_package("a.clock");
    let output = sandbox.rachi(&["plugin", "rollback", "a.clock"]);
    let envelope = assert_json_error(&output, &catalog(), "plugin.no_previous");
    assert_eq!(envelope.error.code, ExitCode::Failure);
    std::fs::write(sandbox.user_plugin_dir("a.clock").join("note.txt"), "mine").unwrap();
    let output = sandbox.rachi(&["plugin", "uninstall", "a.clock"]);
    let envelope = assert_json_error(&output, &catalog(), "plugin.has_unlisted_files");
    assert_eq!(envelope.error.details["files"][0], "note.txt");
    assert!(sandbox.plugin_receipt("a.clock").exists());
}

#[test]
fn install_and_update_refuse_a_manifest_with_findings() {
    let sandbox = Sandbox::new();
    sandbox.package_plugin("a.clock", "1.0.0", "one");
    sandbox.install_package("a.clock");
    sandbox.package_plugin("a.clock", "2.0.0", "two");
    sandbox.package_plugin_manifest(
        "a.clock",
        r#"{"schemaVersion":1,"id":"a.clock","version":"2.0.0","api":"1","kinds":["service","shell"],"requires":{"caps":["no.such.cap"]}}"#,
    );
    let source = path_arg(&sandbox.package_dir("a.clock"));
    for arguments in [
        ["plugin", "update", source.as_str()],
        ["plugin", "update", source.as_str()],
    ] {
        let output = sandbox.rachi(&arguments);
        let envelope = assert_json_error(&output, &catalog(), "plugin.manifest_invalid");
        assert_eq!(envelope.error.code, ExitCode::ProblemsFound);
        assert_eq!(
            envelope.error.details["findings"].as_array().unwrap().len(),
            2
        );
    }
    let output = sandbox.rachi(&["plugin", "update", &source, "--dry-run"]);
    assert_json_error(&output, &catalog(), "plugin.manifest_invalid");
    let fresh = Sandbox::new();
    fresh.package_plugin("b.clock", "1.0.0", "one");
    fresh.package_plugin_manifest(
        "b.clock",
        r#"{"schemaVersion":1,"id":"b.clock","version":"1.0.0","api":"1","kinds":["shell"]}"#,
    );
    let source = path_arg(&fresh.package_dir("b.clock"));
    for flag in [None, Some("--dry-run")] {
        let mut arguments = vec!["plugin", "install", source.as_str()];
        arguments.extend(flag);
        let output = fresh.rachi(&arguments);
        assert_json_error(&output, &catalog(), "plugin.manifest_invalid");
    }
    assert!(!fresh.user_plugin_dir("b.clock").exists());
    assert!(!fresh.plugin_revision_file().exists());
    assert_eq!(
        std::fs::read_to_string(sandbox.user_plugin_dir("a.clock").join("Widget.qml")).unwrap(),
        "one"
    );
}
