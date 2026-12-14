//! `rachi summon` and `rachi schema summon` through the binary: desktop entries in a temporary
//! data directory, the windows and the focus on a socket over the compositor in memory. Nothing
//! is started: the paths that would start an application run under `--dry-run`.

mod common;

use common::wm::World;
use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::json;

const FILES: &str = "[Desktop Entry]\nType=Application\nName=Files\nExec=files --view %U\n";

fn world_with(windows: &[&str]) -> World {
    let world = World::with_windows(windows);
    world.put_entry("org.example.Files", FILES);
    world.put_entry(
        "org.example.Term",
        "[Desktop Entry]\nName=Term\nExec=term\nX-Rachi-MultiWindow=true\n",
    );
    world
}

#[test]
fn dry_run_without_a_window_says_what_it_would_start() {
    let world = world_with(&[]);
    let output = world.run(&["summon", "org.example.Files", "--dry-run"]);
    assert_eq!(
        assert_json_ok(&output, ExitCode::Ok),
        json!({
            "id": "org.example.Files", "action": "start", "window": null,
            "argv": ["files", "--view"], "pid": null, "dry_run": true,
        })
    );
}

#[test]
fn with_a_window_summon_focuses_it_and_starts_nothing() {
    let world = world_with(&["other", "org.example.Files"]);
    let data = world.summon_ok(&["org.example.Files"]);
    assert_eq!(data["action"], "focus");
    assert_eq!(data["dry_run"], false);
    assert_eq!(data["pid"], json!(null));
    let focused = data["window"].as_u64().unwrap();
    let state = world.ok(&["state"]);
    let windows = state["windows"].as_array().unwrap();
    let focused_ids: Vec<_> = windows
        .iter()
        .filter(|window| window["state"]["focused"] == true)
        .map(|window| window["id"].as_u64().unwrap())
        .collect();
    assert_eq!(focused_ids, [focused]);
}

#[test]
fn a_multi_window_app_with_a_window_is_started_again() {
    let world = world_with(&["org.example.Term"]);
    let data = world.summon_ok(&["org.example.Term", "--dry-run"]);
    assert_eq!(data["action"], "start");
    assert_eq!(data["argv"], json!(["term"]));
}

#[test]
fn new_window_starts_a_copy_of_a_single_window_app() {
    let world = world_with(&["org.example.Files"]);
    let data = world.summon_ok(&["org.example.Files.desktop", "--new-window", "--dry-run"]);
    assert_eq!(data["action"], "start");
    assert_eq!(data["id"], "org.example.Files");
}

#[test]
fn an_unknown_id_is_input_invalid() {
    let world = world_with(&[]);
    let output = world.run(&["summon", "nothing.here"]);
    assert_eq!(output.status.code(), Some(2));
    assert_json_error(&output, &catalog(), "input.invalid");
}

#[test]
fn without_the_daemon_summon_is_internal_error() {
    let world = World::without_daemon();
    world.put_entry("org.example.Files", FILES);
    let output = world.run(&["summon", "org.example.Files", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1));
    assert_json_error(&output, &catalog(), "internal.error");
}

#[test]
fn schema_summon() {
    let sandbox = Sandbox::new();
    let document = assert_json_ok(&sandbox.rachi(&["schema", "summon"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_summon", document);
}
