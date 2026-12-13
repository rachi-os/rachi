//! `rachi wm list|info|caps|state|set-default` and `rachi schema wm` through
//! the binary: the registry and `greeter.toml` on a system in a temporary
//! directory, the daemon's reads on a socket over the compositor in memory.

mod common;

use common::wm::World;
use common::{ROOT_UID, Sandbox, USER_UID, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

const NIRI: &str = "usr/share/rachi/modules/wm/niri.toml";
const GREETER: &str = "etc/rachi/greeter.toml";

fn niri_is_installed(sandbox: &Sandbox) {
    sandbox.put(
        NIRI,
        "id = \"niri\"\nkind = \"wm\"\ncontract = 1\ncaps = [\"layout.scrolling\", \"wm.window_actions\"]\n",
    );
}

fn json_of(sandbox: &Sandbox, uid: &str, arguments: &[&str]) -> std::process::Output {
    let mut all = vec!["wm"];
    all.extend(arguments);
    sandbox.rachi_as(uid, &all)
}

fn ok(sandbox: &Sandbox, arguments: &[&str]) -> Value {
    assert_json_ok(&json_of(sandbox, ROOT_UID, arguments), ExitCode::Ok)
}

fn niri_entry(default: bool) -> Value {
    json!({
        "id": "niri",
        "address": "wm.niri",
        "path": "wm/niri.toml",
        "contract": 1,
        "caps": ["layout.scrolling", "wm.window_actions"],
        "default": default,
    })
}

#[test]
fn list_has_one_entry_and_the_default() {
    let sandbox = Sandbox::new();
    niri_is_installed(&sandbox);
    assert_eq!(
        ok(&sandbox, &["list"]),
        json!({"default": "niri", "wms": [niri_entry(true)]})
    );
}

#[test]
fn list_without_a_manifest_is_empty() {
    let sandbox = Sandbox::new();
    assert_eq!(
        ok(&sandbox, &["list"]),
        json!({"default": "niri", "wms": []})
    );
}

#[test]
fn info_gives_the_contract_and_the_caps() {
    let sandbox = Sandbox::new();
    niri_is_installed(&sandbox);
    assert_eq!(ok(&sandbox, &["info", "niri"]), niri_entry(true));
    assert_eq!(ok(&sandbox, &["info", "wm.niri"]), niri_entry(true));
}

#[test]
fn info_of_an_unknown_wm_is_input_invalid() {
    let sandbox = Sandbox::new();
    let output = json_of(&sandbox, ROOT_UID, &["info", "sway"]);
    assert_eq!(output.status.code(), Some(2));
    assert_json_error(&output, &catalog(), "input.invalid");
}

#[test]
fn info_of_hyprland_is_deferred() {
    let sandbox = Sandbox::new();
    let output = json_of(&sandbox, ROOT_UID, &["info", "hyprland"]);
    assert_eq!(output.status.code(), Some(6));
    assert_json_error(&output, &catalog(), "module.deferred");
}

#[test]
fn info_of_a_wm_nobody_installed_is_not_installed() {
    let sandbox = Sandbox::new();
    let output = json_of(&sandbox, ROOT_UID, &["info", "niri"]);
    assert_eq!(output.status.code(), Some(2));
    assert_json_error(&output, &catalog(), "module.not_installed");
}

#[test]
fn caps_come_from_the_registry_without_a_daemon() {
    let sandbox = Sandbox::new();
    niri_is_installed(&sandbox);
    assert_eq!(
        ok(&sandbox, &["caps"]),
        json!({
            "wm": "wm.niri", "contract": 1, "source": "registry",
            "caps": ["layout.scrolling", "wm.window_actions"],
        })
    );
}

#[test]
fn caps_come_from_the_daemon_when_it_runs() {
    let world = World::new();
    let caps = world.ok(&["caps"]);
    assert_eq!(caps["source"], "daemon");
    assert_eq!(caps["wm"], "wm.mem");
    assert!(
        caps["caps"]
            .as_array()
            .unwrap()
            .contains(&json!("layout.floating"))
    );
}

#[test]
fn state_reads_outputs_workspaces_and_windows() {
    let world = World::new();
    let state = world.ok(&["state"]);
    assert_eq!(state["wm"], "wm.mem");
    for key in ["workspaces", "windows", "outputs"] {
        assert!(state[key].is_array(), "{key}: {state}");
    }
    assert_eq!(state["workspaces"].as_array().unwrap().len(), 2);
}

#[test]
fn state_without_the_daemon_is_internal_error() {
    let world = World::without_daemon();
    let output = world.rachi(&["state"]);
    assert_eq!(output.status.code(), Some(1));
    assert_json_error(&output, &catalog(), "internal.error");
}

#[test]
fn set_default_writes_greeter_toml_once() {
    let sandbox = Sandbox::new();
    let first = ok(&sandbox, &["set-default", "niri"]);
    assert_eq!(
        first,
        json!({"wm": "niri", "previous": "niri", "changed": true, "dry_run": false})
    );
    let text = std::fs::read_to_string(sandbox.root().join(GREETER)).unwrap();
    assert!(text.contains("wm = \"niri\""), "{text}");
    assert_eq!(ok(&sandbox, &["set-default", "niri"])["changed"], false);
}

#[test]
fn set_default_keeps_what_greeter_toml_already_says() {
    let sandbox = Sandbox::new();
    sandbox.put(GREETER, "# the greeter\nscale = 2\n");
    ok(&sandbox, &["set-default", "niri"]);
    let text = std::fs::read_to_string(sandbox.root().join(GREETER)).unwrap();
    assert!(text.contains("# the greeter") && text.contains("scale = 2"));
    assert!(text.contains("wm = \"niri\""));
}

#[test]
fn set_default_dry_run_writes_nothing() {
    let sandbox = Sandbox::new();
    let before = sandbox.files();
    let plan = ok(&sandbox, &["set-default", "niri", "--dry-run"]);
    assert_eq!(plan["changed"], true);
    assert_eq!(plan["dry_run"], true);
    assert_eq!(sandbox.files(), before);
}

#[test]
fn set_default_of_an_unknown_wm_is_input_invalid() {
    let sandbox = Sandbox::new();
    let output = json_of(&sandbox, ROOT_UID, &["set-default", "sway"]);
    assert_eq!(output.status.code(), Some(2));
    assert_json_error(&output, &catalog(), "input.invalid");
}

#[test]
fn set_default_of_hyprland_is_deferred_even_as_a_plan() {
    let sandbox = Sandbox::new();
    for extra in [
        &["set-default", "hyprland"][..],
        &["set-default", "hyprland", "--dry-run"],
    ] {
        let output = json_of(&sandbox, ROOT_UID, extra);
        assert_eq!(output.status.code(), Some(6));
        assert_json_error(&output, &catalog(), "module.deferred");
    }
    assert!(!sandbox.root().join(GREETER).exists());
}

#[test]
fn set_default_needs_root() {
    let sandbox = Sandbox::new();
    let output = json_of(&sandbox, USER_UID, &["set-default", "niri"]);
    assert_eq!(output.status.code(), Some(3));
    assert_json_error(&output, &catalog(), "auth.required");
    assert!(!sandbox.root().join(GREETER).exists());
}

#[test]
fn set_default_refuses_a_greeter_toml_nobody_can_read() {
    let sandbox = Sandbox::new();
    sandbox.put(GREETER, "wm = [");
    let output = json_of(&sandbox, ROOT_UID, &["set-default", "niri"]);
    assert_eq!(output.status.code(), Some(4));
    assert_json_error(&output, &catalog(), "module.config_invalid");
    assert_eq!(
        std::fs::read_to_string(sandbox.root().join(GREETER)).unwrap(),
        "wm = ["
    );
}

#[test]
fn the_default_is_listed_after_it_is_set() {
    let sandbox = Sandbox::new();
    niri_is_installed(&sandbox);
    sandbox.put(GREETER, "schema = 1\nwm = \"niri\"\n");
    assert_eq!(ok(&sandbox, &["list"])["default"], "niri");
}

#[test]
fn schema_wm() {
    let sandbox = Sandbox::new();
    let output = sandbox.rachi(&["schema", "wm"]);
    let document = assert_json_ok(&output, ExitCode::Ok);
    insta::assert_json_snapshot!("schema_wm", document);
}
