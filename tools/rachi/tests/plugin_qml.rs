//! `rachi plugin validate <dir>` reads the QML and JavaScript of the plugin with the checker of
//! `rachi-dev qml-lint` (`rachi-qml-lint`): one fixture plugin per violation, each refused with its finding.
//!
//! The fixtures are `crates/rachi-plugin/tests/fixtures/qml/<name>`: a valid manifest and one violation.

mod common;

use std::path::{Path, PathBuf};

use common::Sandbox;
use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use rachi_qml_lint::REPO_PLUGIN_DIRS;
use serde_json::Value;

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> PathBuf {
    repository_root()
        .join("crates/rachi-plugin/tests/fixtures/qml")
        .join(name)
}

fn validate(directory: &Path, expected: ExitCode) -> Value {
    let sandbox = Sandbox::new();
    assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", directory.to_str().unwrap()]),
        expected,
    )
}

/// The plugin is refused (code 4) with exactly one finding: this id, this evidence.
fn refused(name: &str, id: &str, evidence_start: &str) {
    let report = validate(&fixture(name), ExitCode::ProblemsFound);
    assert_eq!(report["ok"], false, "{name}");
    let findings = report["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{name}: {findings:?}");
    assert_eq!(findings[0]["id"], id, "{name}");
    let evidence = findings[0]["evidence"].as_str().unwrap();
    assert!(evidence.starts_with(evidence_start), "{name}: {evidence}");
}

#[test]
fn evil_plugin_process() {
    refused(
        "evil_process",
        "plugin.qml_runtime_boundary",
        "Widget.qml:4: Process:",
    );
}

#[test]
fn evil_plugin_xml_http_request() {
    refused(
        "evil_xhr",
        "plugin.qml_runtime_boundary",
        "Widget.qml:5: XMLHttpRequest:",
    );
}

#[test]
fn evil_plugin_file_load() {
    refused(
        "evil_file_load",
        "plugin.qml_runtime_boundary",
        "Widget.qml:4: a `file:` load:",
    );
}

#[test]
fn evil_plugin_http_load() {
    refused(
        "evil_http_load",
        "plugin.qml_runtime_boundary",
        "Widget.qml:4: a `https:` load:",
    );
}

#[test]
fn evil_plugin_quickshell_io() {
    refused(
        "evil_quickshell_io",
        "plugin.qml_runtime_boundary",
        "Widget.qml:2: Quickshell.Io:",
    );
}

#[test]
fn evil_plugin_loop() {
    refused("evil_loop", "plugin.qml_js_loop", "Widget.qml:8: `for`:");
}

#[test]
fn evil_plugin_loop_method() {
    refused(
        "evil_loop_method",
        "plugin.qml_js_loop",
        "Widget.qml:5: `map`:",
    );
}

#[test]
fn evil_plugin_long_function() {
    refused(
        "evil_long_function",
        "plugin.qml_js_function_length",
        "Widget.qml:6: a JS function of 17 lines",
    );
}

#[test]
fn evil_plugin_xml_http_request_in_javascript() {
    refused(
        "evil_js_xhr",
        "plugin.qml_runtime_boundary",
        "net.js:4: XMLHttpRequest:",
    );
}

/// The repository exempts its host adapters by path; a plugin cannot borrow the exemption by the name of a file.
#[test]
fn evil_plugin_file_named_like_a_host_adapter() {
    refused(
        "evil_adapter_name",
        "plugin.qml_runtime_boundary",
        "apps/rachi-shell/Rachi/Shell/Plugins/PluginHost.qml:4: Process:",
    );
}

#[test]
fn evil_plugin_file_named_like_a_test() {
    refused(
        "evil_test_name",
        "plugin.qml_js_loop",
        "tst_widget.qml:7: `while`:",
    );
}

#[cfg(unix)]
#[test]
fn evil_plugin_symlink_is_not_followed() {
    let sandbox = Sandbox::new();
    let plugin = sandbox.home().join("linked");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::copy(
        fixture("clean").join("manifest.json"),
        plugin.join("manifest.json"),
    )
    .unwrap();
    std::fs::write(plugin.join("Widget.qml"), "import QtQuick\n\nItem {\n}\n").unwrap();
    std::os::unix::fs::symlink(
        fixture("evil_process").join("Widget.qml"),
        plugin.join("Outside.qml"),
    )
    .unwrap();
    let report = assert_json_ok(
        &sandbox.rachi(&["plugin", "validate", plugin.to_str().unwrap()]),
        ExitCode::ProblemsFound,
    );
    let findings = report["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0]["id"], "plugin.file_not_checked");
    assert_eq!(
        findings[0]["evidence"],
        "Outside.qml: a symlink, not followed"
    );
}

#[test]
fn a_clean_plugin_with_qml_passes_validate() {
    let report = validate(&fixture("clean"), ExitCode::Ok);
    assert_eq!(report["ok"], true);
    assert_eq!(report["findings"].as_array().unwrap().len(), 0);
}

/// The plugins that ship from this repository. The list is `rachi_qml_lint::REPO_PLUGIN_DIRS`, which
/// `rachi-dev qml-lint` walks too. It is empty now and this test says so: the first plugin changes the
/// expected list here, in the same change that adds its directory.
#[test]
fn repo_plugins_pass_validate() {
    const EXPECTED: &[&str] = &[];
    assert_eq!(
        REPO_PLUGIN_DIRS, EXPECTED,
        "the list of repository plugins changed: update EXPECTED, every listed plugin is validated below"
    );
    for directory in REPO_PLUGIN_DIRS {
        let report = validate(&repository_root().join(directory), ExitCode::Ok);
        assert_eq!(report["ok"], true, "{directory}: {report}");
    }
    println!(
        "repo_plugins_pass_validate: {} plugins of the repository validated",
        REPO_PLUGIN_DIRS.len()
    );
}

const CLEAN_QML: &str = "import QtQuick\n\nItem {}\n";

fn evil_qml() -> String {
    std::fs::read_to_string(fixture("evil_process").join("Widget.qml")).unwrap()
}

/// `plugin.qml_invalid`, code 4, the findings of `validate` in the details.
fn assert_qml_refused(sandbox: &Sandbox, arguments: &[&str]) {
    use rachi_agent::testing::assert_json_error;
    let output = sandbox.rachi(arguments);
    let envelope = assert_json_error(&output, &common::catalog(), "plugin.qml_invalid");
    assert_eq!(
        envelope.error.code,
        ExitCode::ProblemsFound,
        "{arguments:?}"
    );
    let findings = envelope.error.details["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{arguments:?}: {findings:?}");
    assert_eq!(findings[0]["id"], "plugin.qml_runtime_boundary");
    let evidence = findings[0]["evidence"].as_str().unwrap();
    assert!(evidence.starts_with("Widget.qml:4: Process:"), "{evidence}");
}

/// ADR-0066 p. 5: what `validate` refuses, `install` does not install. Nothing on disk changes.
#[test]
fn install_refuses_a_plugin_whose_qml_has_findings() {
    let sandbox = Sandbox::new();
    sandbox.package_plugin("a.clock", "1.0.0", &evil_qml());
    let source = sandbox.package_dir("a.clock");
    let source = source.to_str().unwrap();
    let before = sandbox.files();
    assert_qml_refused(&sandbox, &["plugin", "install", source]);
    assert_qml_refused(&sandbox, &["plugin", "install", source, "--dry-run"]);
    assert_eq!(
        sandbox.files(),
        before,
        "a refused install changed the disk"
    );
    assert!(!sandbox.user_plugin_dir("a.clock").exists());
    assert!(
        !sandbox
            .user_plugin_dir("a.clock")
            .parent()
            .unwrap()
            .exists()
    );

    // The subject is alive: without the process the same package installs.
    sandbox.package_plugin("a.clock", "1.0.0", CLEAN_QML);
    sandbox.install_package("a.clock");
    assert!(
        sandbox
            .user_plugin_dir("a.clock")
            .join("Widget.qml")
            .is_file()
    );
}

/// The same for `update`: the installed version stays as it is, and stays enabled or not as it was.
#[test]
fn update_refuses_a_plugin_whose_qml_has_findings() {
    let sandbox = Sandbox::new();
    sandbox.package_plugin("a.clock", "1.0.0", CLEAN_QML);
    sandbox.install_package("a.clock");
    sandbox.package_plugin("a.clock", "2.0.0", &evil_qml());
    let source = sandbox.package_dir("a.clock");
    let source = source.to_str().unwrap();
    let before = sandbox.files();
    assert_qml_refused(&sandbox, &["plugin", "update", source]);
    assert_qml_refused(&sandbox, &["plugin", "update", source, "--dry-run"]);
    assert_eq!(sandbox.files(), before, "a refused update changed the disk");
    let installed = std::fs::read_to_string(sandbox.user_plugin_dir("a.clock").join("Widget.qml"));
    assert_eq!(installed.unwrap(), CLEAN_QML);

    sandbox.package_plugin("a.clock", "2.0.0", CLEAN_QML);
    sandbox.update_package("a.clock");
}
