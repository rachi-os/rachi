//! `rachi layout` against the layout service on a socket, over the compositor
//! in memory (workspace 1 `main` is active, 2 `second`).

mod common;

use std::process::Command;

use common::catalog;
use common::layout::World;
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::json;

#[test]
fn set_get_and_list_have_these_shapes() {
    let world = World::new();
    assert_eq!(
        world.ok(&["get"]),
        json!({"workspace": 1, "mode": "scrolling"})
    );
    assert_eq!(
        world.ok(&["set", "floating"]),
        json!({
            "workspace": 1, "mode": "floating", "previous": "scrolling",
            "changed": true, "dry_run": false, "skipped": []
        })
    );
    assert_eq!(world.ok(&["get"])["mode"], "floating");
    assert_eq!(
        world.ok(&["set", "floating", "--workspace", "1"])["changed"],
        false
    );
    assert_eq!(
        world.modes(),
        json!([
            {"workspace": 1, "mode": "floating"},
            {"workspace": 2, "mode": "scrolling"}
        ])
    );
}

#[test]
fn the_workspace_is_named_or_the_active_one() {
    let world = World::new();
    world.ok(&["set", "floating", "--workspace", "2"]);
    assert_eq!(world.ok(&["get", "--workspace", "2"])["mode"], "floating");
    assert_eq!(world.ok(&["get"])["mode"], "scrolling");
}

#[test]
fn layout_set_unknown_workspace() {
    let world = World::new();
    let output = world.rachi(&["set", "floating", "--workspace", "99"]);
    assert_eq!(output.status.code(), Some(2));
    assert_json_error(&output, &catalog(), "input.invalid");
    assert_eq!(world.ok(&["get", "--workspace", "1"])["mode"], "scrolling");
}

#[test]
fn an_unknown_mode_is_code_2() {
    let world = World::new();
    assert_eq!(world.rachi(&["set", "spiral"]).status.code(), Some(2));
}

#[test]
fn a_mode_the_daemon_cannot_do_is_code_6_and_changes_nothing() {
    let world = World::new();
    let output = world.rachi(&["set", "tiling"]);
    assert_eq!(output.status.code(), Some(6));
    assert_json_error(&output, &catalog(), "module.unsupported");
    assert_eq!(world.ok(&["get"])["mode"], "scrolling");
}

#[test]
fn next_goes_round_and_skips_tiling_while_it_is_refused() {
    let world = World::new();
    let first = world.ok(&["next"]);
    assert_eq!(first["mode"], "floating");
    assert_eq!(first["previous"], "scrolling");
    assert_eq!(first["skipped"], json!(["tiling"]));
    let second = world.ok(&["next"]);
    assert_eq!(second["mode"], "scrolling");
    assert_eq!(second["skipped"], json!([]));
    assert_eq!(world.ok(&["next", "--workspace", "2"])["workspace"], 2);
}

#[test]
fn dry_run_changes_nothing() {
    let world = World::new();
    let set = world.ok(&["set", "floating", "--dry-run"]);
    assert_eq!(set["mode"], "floating");
    assert_eq!(set["dry_run"], true);
    assert_eq!(set["changed"], true);
    let next = world.ok(&["next", "--dry-run"]);
    assert_eq!(next["mode"], "floating");
    assert_eq!(next["dry_run"], true);
    assert_eq!(world.ok(&["get"])["mode"], "scrolling");
}

#[test]
fn what_a_person_reads() {
    let world = World::new();
    let said = [
        &["set", "floating", "--dry-run"][..],
        &["set", "floating"],
        &["get"],
        &["list"],
        &["next"],
    ]
    .map(|arguments| {
        format!(
            "$ rachi layout {}\n{}",
            arguments.join(" "),
            world.plain(arguments)
        )
    });
    insta::assert_snapshot!(said.join("\n"));
}

#[test]
fn without_the_daemon_it_is_an_error_naming_it() {
    let directory = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["layout", "get", "--json"])
        .env("XDG_RUNTIME_DIR", directory.path())
        .env("HOME", directory.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let error = assert_json_error(&output, &catalog(), "internal.error");
    assert!(error.error.message.contains("rachi-layoutd is not running"));
}

#[test]
fn the_files_schema_and_the_validation_of_layouts_toml() {
    let directory = tempfile::tempdir().unwrap();
    let run = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rachi"))
            .args(arguments)
            .arg("--json")
            .env_remove("XDG_RUNTIME_DIR")
            .env("XDG_CONFIG_HOME", directory.path())
            .env("HOME", directory.path())
            .output()
            .unwrap()
    };
    let schema = assert_json_ok(&run(&["schema", "layouts"]), ExitCode::Ok);
    assert_eq!(
        schema,
        serde_json::to_value(schemars::schema_for!(rachi_wm::layout::LayoutsToml)).unwrap()
    );
    assert_json_ok(&run(&["config", "validate"]), ExitCode::Ok);
    std::fs::create_dir_all(directory.path().join("rachi")).unwrap();
    std::fs::write(
        directory.path().join("rachi").join("layouts.toml"),
        "default = \"spiral\"\n",
    )
    .unwrap();
    let broken = assert_json_ok(&run(&["config", "validate"]), ExitCode::ProblemsFound);
    assert_eq!(broken["issues"][0]["file"], "layouts.toml");
}
