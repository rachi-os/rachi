//! The pacman hook of the system plugins (`distributions/arch/hooks`): its text against the
//! rules of the hook format and the packaging list, and its command through the binary.

mod common;

use common::Sandbox;
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use rachi_paths::SystemPaths;

const HOOK: &str = include_str!("../../../distributions/arch/hooks/10-rachi-plugins.hook");
const SCRIPT: &str = include_str!("../../../distributions/arch/hooks/plugin-revision");
const PACKAGING: &str = include_str!("../../../distributions/arch/packaging/files.toml");

/// The `key = value` lines of the section `[name]`, in order.
fn section(name: &str) -> Vec<(String, String)> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in HOOK.lines().map(str::trim) {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
        {
            inside = header == name;
        } else if inside {
            let (key, value) = line.split_once('=').unwrap_or((line, ""));
            found.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    found
}

fn values<'text>(pairs: &'text [(String, String)], key: &str) -> Vec<&'text str> {
    pairs
        .iter()
        .filter(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
        .collect()
}

fn installed_as(from: &str) -> (String, String) {
    let document: toml_edit::DocumentMut = PACKAGING.parse().unwrap();
    let files = document["file"].as_array_of_tables().unwrap();
    let entry = files
        .iter()
        .find(|entry| entry["from"].as_str() == Some(from))
        .unwrap_or_else(|| panic!("{from} is not in files.toml"));
    (
        entry["to"].as_str().unwrap().to_owned(),
        entry["mode"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn the_hook_text_follows_the_format_and_the_packaging() {
    let trigger = section("Trigger");
    let mut operations = values(&trigger, "Operation");
    operations.sort_unstable();
    assert_eq!(operations, ["Install", "Remove", "Upgrade"]);
    assert_eq!(values(&trigger, "Type"), ["Path"]);
    let plugins = SystemPaths::default().plugins_dir();
    let target = format!("{}/*", plugins.strip_prefix("/").unwrap().display());
    assert_eq!(values(&trigger, "Target"), [target.as_str()]);

    let action = section("Action");
    assert_eq!(values(&action, "When"), ["PostTransaction"]);
    assert_eq!(values(&action, "Description").len(), 1);
    assert!(
        values(&action, "AbortOnFail").is_empty()
            && !action.iter().any(|(key, _)| key == "AbortOnFail"),
        "a post-transaction hook cannot abort and must not claim to"
    );
    let (script_home, script_mode) = installed_as("hooks/plugin-revision");
    assert_eq!(values(&action, "Exec"), [script_home.as_str()]);
    assert_eq!(script_mode, "755");
    let (hook_home, hook_mode) = installed_as("hooks/10-rachi-plugins.hook");
    assert_eq!(hook_mode, "644");
    assert_eq!(
        std::path::Path::new(&hook_home).extension().unwrap(),
        "hook"
    );
    let sections: Vec<&str> = HOOK.lines().filter(|line| line.starts_with('[')).collect();
    assert_eq!(sections, ["[Trigger]", "[Action]"]);
}

#[test]
fn the_script_runs_the_command_with_a_transaction_of_its_parent() {
    assert!(SCRIPT.starts_with("#!/bin/sh\n"));
    assert!(SCRIPT.contains("plugin revision bump --system --transaction"));
    assert!(SCRIPT.contains("$PPID"));
    assert!(!SCRIPT.contains("sudo"));
}

fn system_plugin(sandbox: &Sandbox, id: &str, version: &str) {
    let directory = SystemPaths::new(sandbox.root())
        .plugins_dir()
        .strip_prefix(sandbox.root())
        .unwrap()
        .join(id);
    let relative = directory.to_string_lossy().into_owned();
    sandbox.put(
        &format!("{relative}/manifest.json"),
        &format!(
            r#"{{"schemaVersion":1,"id":"{id}","version":"{version}","api":"1","kinds":["service"]}}"#
        ),
    );
    sandbox.put(&format!("{relative}/Widget.qml"), "Item {}\n");
}

fn revision_of(sandbox: &Sandbox) -> u64 {
    let text =
        std::fs::read_to_string(SystemPaths::new(sandbox.root()).plugin_revision_file()).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap()["revision"]
        .as_u64()
        .unwrap()
}

#[test]
fn the_bump_command_is_idempotent_per_transaction_through_the_binary() {
    let sandbox = Sandbox::new();
    system_plugin(&sandbox, "a.clock", "1.0.0");
    let arguments = [
        "plugin",
        "revision",
        "bump",
        "--system",
        "--transaction",
        "42-1",
    ];
    let first = assert_json_ok(&sandbox.rachi(&arguments), ExitCode::Ok);
    assert_eq!(first["skipped"], false);
    assert_eq!(first["refreshed"], serde_json::json!(["a.clock"]));
    assert_eq!(first["revision"], 1);
    let second = assert_json_ok(&sandbox.rachi(&arguments), ExitCode::Ok);
    assert_eq!(second["skipped"], true);
    assert_eq!(revision_of(&sandbox), 1);
    let listed = assert_json_ok(&sandbox.rachi(&["plugin", "list"]), ExitCode::Ok);
    assert_eq!(listed["plugins"][0]["status"], "ready");
    system_plugin(&sandbox, "a.clock", "2.0.0");
    let other = [
        "plugin",
        "revision",
        "bump",
        "--system",
        "--transaction",
        "43-1",
    ];
    assert_eq!(
        assert_json_ok(&sandbox.rachi(&other), ExitCode::Ok)["revision"],
        2
    );
}

#[test]
fn the_bump_dry_run_writes_nothing_and_the_flag_and_id_are_checked() {
    let sandbox = Sandbox::new();
    system_plugin(&sandbox, "a.clock", "1.0.0");
    let planned = assert_json_ok(
        &sandbox.rachi(&["plugin", "revision", "bump", "--system", "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["refreshed"], serde_json::json!(["a.clock"]));
    assert!(
        !SystemPaths::new(sandbox.root())
            .plugin_revision_file()
            .exists()
    );
    assert_json_error(
        &sandbox.rachi(&["plugin", "revision", "bump"]),
        &common::catalog(),
        "input.invalid",
    );
    assert_json_error(
        &sandbox.rachi(&[
            "plugin",
            "revision",
            "bump",
            "--system",
            "--transaction",
            "a b",
        ]),
        &common::catalog(),
        "input.invalid",
    );
}
