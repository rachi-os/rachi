//! `rachi-dev qml-lint` end to end on fixture trees under `qml_lint_fixtures/`, one per violation.
//!
//! The import rules are read in Rust, so those tests run with an empty `PATH`: no `qmake6`, no Qt.
//! The tests of the `qmllint` half run only where `qmake6` is found.

use std::path::PathBuf;
use std::process::{Command, Output};

use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use serde_json::Value;
use tempfile::TempDir;

fn fixture_root(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/qml_lint_fixtures")
        .join(name)
}

fn run(name: &str, path: Option<&TempDir>, require_qt: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rachi-dev"));
    command
        .args(["qml-lint", "--json", "--root"])
        .arg(fixture_root(name))
        .env_remove("REQUIRE_QT");
    if let Some(empty) = path {
        command.env("PATH", empty.path());
    }
    if require_qt {
        command.env("REQUIRE_QT", "1");
    }
    command.output().expect("rachi-dev starts")
}

fn without_qt(name: &str) -> (ExitCode, Value) {
    let empty = TempDir::new().unwrap();
    let output = run(name, Some(&empty), false);
    let code = match output.status.code() {
        Some(0) => ExitCode::Ok,
        _ => ExitCode::ProblemsFound,
    };
    (code, assert_json_ok(&output, code))
}

fn rules(document: &Value) -> Vec<String> {
    document["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["rule"].as_str().unwrap().to_owned())
        .collect()
}

fn qt_is_installed() -> bool {
    Command::new("qmake6")
        .args(["-query", "QT_INSTALL_BINS"])
        .output()
        .is_ok_and(|output| output.status.success())
}

#[test]
fn clean_fixture_passes_and_reports_the_skipped_qmllint() {
    let (code, document) = without_qt("clean");
    assert_eq!(code, ExitCode::Ok);
    assert_eq!(document["findings"].as_array().unwrap().len(), 0);
    assert_eq!(document["files"], 1);
    assert_eq!(document["qmllint"], "skipped");
    assert!(
        document["skipped_reason"]
            .as_str()
            .unwrap()
            .contains("qmake6")
    );
}

#[test]
fn each_forbidden_import_has_its_finding() {
    let cases = [
        ("evil_rachi_core", "host-import", 2),
        ("evil_quickshell", "host-import", 2),
        ("evil_quickshell_io", "host-import", 2),
        ("evil_controls_default", "import-not-allowed", 2),
        ("evil_window", "import-not-allowed", 2),
        ("evil_qt5compat", "import-not-allowed", 2),
        ("evil_singleton_layouts", "singleton-import", 3),
        ("evil_singleton_host", "host-import", 3),
    ];
    for (name, rule, line) in cases {
        let (code, document) = without_qt(name);
        assert_eq!(code, ExitCode::ProblemsFound, "{name}");
        assert_eq!(rules(&document), [rule], "{name}");
        assert_eq!(document["findings"][0]["line"], line, "{name}");
    }
}

#[test]
fn each_runtime_boundary_rule_has_its_finding() {
    let cases = [
        ("evil_process", "runtime-boundary", 4),
        ("evil_xhr", "runtime-boundary", 5),
        ("evil_file_load", "runtime-boundary", 4),
        ("evil_http_load", "runtime-boundary", 4),
        ("evil_quickshell_io_outside", "runtime-boundary", 2),
        ("evil_loop", "js-loop", 6),
        ("evil_loop_method", "js-loop", 5),
        ("evil_long_function", "js-function-length", 5),
    ];
    for (name, rule, line) in cases {
        let (code, document) = without_qt(name);
        assert_eq!(code, ExitCode::ProblemsFound, "{name}");
        assert_eq!(rules(&document), [rule], "{name}");
        assert_eq!(document["findings"][0]["line"], line, "{name}");
    }
}

#[test]
fn each_literal_rule_has_its_finding() {
    let cases = [
        ("evil_numeric_literal", "numeric-literal", 5),
        ("evil_horizontal_x", "horizontal-x", 4),
        ("evil_direction_compare", "direction-compare", 4),
        ("evil_user_string", "user-string-literal", 5),
        ("evil_qstr", "qt-translation", 4),
    ];
    for (name, rule, line) in cases {
        let (code, document) = without_qt(name);
        assert_eq!(code, ExitCode::ProblemsFound, "{name}");
        assert_eq!(rules(&document), [rule], "{name}");
        assert_eq!(document["findings"][0]["line"], line, "{name}");
    }
}

#[test]
fn each_accessibility_rule_has_its_finding() {
    let cases = [
        (
            "evil_interactive_without_accessible",
            "interactive-without-accessible",
            4,
            2,
        ),
        (
            "evil_accessible_name_source",
            "accessible-name-source",
            6,
            1,
        ),
    ];
    for (name, rule, line, count) in cases {
        let (code, document) = without_qt(name);
        assert_eq!(code, ExitCode::ProblemsFound, "{name}");
        assert_eq!(rules(&document), vec![rule; count], "{name}");
        assert_eq!(document["findings"][0]["line"], line, "{name}");
    }
}

#[test]
fn an_accessible_component_with_a_required_property_is_clean() {
    let (code, document) = without_qt("clean_accessible");
    assert_eq!(code, ExitCode::Ok);
    assert_eq!(document["findings"].as_array().unwrap().len(), 0);
    if qt_is_installed() {
        let document = assert_json_ok(&run("clean_accessible", None, false), ExitCode::Ok);
        assert_eq!(document["qmllint"], "ran");
    }
}

#[test]
fn anchors_tokens_minima_and_i18n_are_not_findings() {
    let (code, document) = without_qt("clean_literals");
    assert_eq!(code, ExitCode::Ok);
    assert_eq!(document["findings"].as_array().unwrap().len(), 0);
}

#[test]
fn a_missing_qmllint_is_a_failure_with_require_qt() {
    let empty = TempDir::new().unwrap();
    let output = run("clean", Some(&empty), true);
    let document = assert_json_ok(&output, ExitCode::ProblemsFound);
    assert_eq!(rules(&document), ["qt-missing"]);
}

#[test]
fn qmllint_warnings_are_findings() {
    if !qt_is_installed() {
        return;
    }
    let document = assert_json_ok(
        &run("evil_qmllint_warning", None, false),
        ExitCode::ProblemsFound,
    );
    assert_eq!(document["qmllint"], "ran");
    assert_eq!(rules(&document), ["qmllint-warning"]);
}

#[test]
fn a_clean_fixture_passes_qmllint() {
    if !qt_is_installed() {
        return;
    }
    let document = assert_json_ok(&run("clean", None, false), ExitCode::Ok);
    assert_eq!(document["qmllint"], "ran");
}
