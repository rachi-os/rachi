//! `niri validate` and the reload request, with a fake program and a fake socket; never the real niri.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use niri_ipc::Request;
use rachi_niri_bridge::actions;
use rachi_niri_bridge::validate::run;
use rachi_wm::IssueLevel;
use rachi_wm::bridge::protocol::ValidateConfigParams;
use serde_json::json;

/// A program that writes its arguments and the file it was given to `log`, then ends with `exit`.
fn fake_niri(directory: &Path, exit: i32, says: &str) -> std::path::PathBuf {
    let program = directory.join("fake-niri");
    let log = directory.join("log");
    fs::write(
        &program,
        format!(
            "#!/bin/sh\necho \"$@\" > '{log}'\ncat \"$3\" >> '{log}'\necho '{says}' >&2\nexit {exit}\n",
            log = log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

fn params() -> ValidateConfigParams {
    ValidateConfigParams {
        entry: "rachi-wm.kdl".into(),
        files: BTreeMap::from([("rachi-wm.kdl".into(), "layout { gaps 4 }\n".into())]),
    }
}

#[test]
fn validate_runs_the_program_on_the_file() {
    let directory = tempfile::tempdir().unwrap();
    let program = fake_niri(directory.path(), 0, "");
    assert_eq!(run(&program, &params()).unwrap(), vec![]);
    let log = fs::read_to_string(directory.path().join("log")).unwrap();
    let (arguments, content) = log.split_once('\n').unwrap();
    assert!(arguments.starts_with("validate -c "), "{arguments}");
    assert!(arguments.ends_with("/rachi-wm.kdl"), "{arguments}");
    assert_eq!(content, "layout { gaps 4 }\n");
}

#[test]
fn a_refusal_of_the_program_is_one_error_issue_with_its_words() {
    let directory = tempfile::tempdir().unwrap();
    let program = fake_niri(directory.path(), 1, "unknown node `gapz`");
    let issues = run(&program, &params()).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].level, IssueLevel::Error);
    assert_eq!(issues[0].message, "unknown node `gapz`");
}

#[test]
fn a_missing_program_is_an_internal_error_and_a_path_in_a_name_is_refused() {
    let missing = Path::new("/nonexistent-dir/niri");
    assert_eq!(run(missing, &params()).unwrap_err().id(), "internal.error");
    let mut escaping = params();
    escaping.files.insert("../evil.kdl".into(), "x".into());
    assert_eq!(run(missing, &escaping).unwrap_err().id(), "input.invalid");
}

#[test]
fn reload_is_the_load_config_file_action() {
    assert_eq!(
        serde_json::to_value(actions::reload()).unwrap(),
        json!({"Action": {"LoadConfigFile": {"path": null}}})
    );
    assert!(matches!(actions::reload(), Request::Action(_)));
}
