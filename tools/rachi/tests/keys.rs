//! `rachi keys list|set|unset|reset|conflicts` through the binary: `HOME` and
//! `XDG_CONFIG_HOME` in a temporary directory, no compositor running.

mod common;

use common::{Sandbox, USER_UID, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

const USER_WM_TOML: &str = ".config/rachi/wm.toml";
const GENERATED: &str = ".config/niri/rachi-wm.kdl";
const GREETER: &str = "etc/rachi/greeter.toml";

/// The words after `--` stay last: they are the program of a bind, and the
/// flags the sandbox adds must not become its arguments.
fn keys(sandbox: &Sandbox, arguments: &[&str]) -> std::process::Output {
    let split = arguments
        .iter()
        .position(|word| *word == "--")
        .unwrap_or(arguments.len());
    let (head, tail) = arguments.split_at(split);
    let mut all = vec!["keys"];
    all.extend(head);
    let mut command = sandbox.command(USER_UID, &all);
    command.arg("--json").args(tail);
    command.output().expect("rachi starts")
}

fn ok(sandbox: &Sandbox, arguments: &[&str]) -> Value {
    assert_json_ok(&keys(sandbox, arguments), ExitCode::Ok)
}

fn user_file(sandbox: &Sandbox) -> Option<Vec<u8>> {
    std::fs::read(sandbox.home().join(USER_WM_TOML)).ok()
}

fn generated(sandbox: &Sandbox) -> String {
    std::fs::read_to_string(sandbox.home().join(GENERATED)).unwrap_or_default()
}

fn entry(listing: &Value, chord: &str) -> Value {
    listing["binds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|bind| bind["chord"] == chord)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn list_gives_the_default_binds() {
    let sandbox = Sandbox::new();
    let printed = keys(&sandbox, &["list"]);
    let listing = assert_json_ok(&printed, ExitCode::Ok);
    assert_eq!(listing["binds"].as_array().unwrap().len(), 93);
    let terminal = entry(&listing, "Super+Return");
    assert_eq!(terminal["layer"], "default");
    assert_eq!(terminal["command"], json!(["alacritty"]));
    assert_eq!(terminal["title"], "Open a terminal");
    assert_eq!(terminal["off"], false);
    assert_eq!(entry(&listing, "Super+Q")["action"], "window.close");
    assert_eq!(entry(&listing, "Super+Q")["repeat"], false);
    let home = sandbox.home().display().to_string();
    assert!(!String::from_utf8_lossy(&printed.stdout).contains(&home));
}

#[test]
fn set_a_command_writes_the_file_and_generates() {
    let sandbox = Sandbox::new();
    let report = ok(
        &sandbox,
        &[
            "set",
            "Super+F5",
            "--title",
            "Browser",
            "--",
            "firefox",
            "--private-window",
        ],
    );
    assert_eq!(report["dry_run"], false);
    assert_eq!(report["changes"][0]["key"], "wm.bind.Super+F5");
    assert_eq!(report["generation"]["files"][0]["name"], "rachi-wm.kdl");
    let text = String::from_utf8(user_file(&sandbox).unwrap()).unwrap();
    assert!(text.contains("Super+F5"), "{text}");
    assert!(generated(&sandbox).contains("Mod+F5"));
    let listing = ok(&sandbox, &["list"]);
    let bind = entry(&listing, "Super+F5");
    assert_eq!(bind["layer"], "user");
    assert_eq!(bind["command"], json!(["firefox", "--private-window"]));
}

#[test]
fn set_an_action_with_an_arg() {
    let sandbox = Sandbox::new();
    ok(
        &sandbox,
        &[
            "set",
            "Shift+Super+F6",
            "--action",
            "workspace.focus",
            "--arg",
            "7",
        ],
    );
    let bind = entry(&ok(&sandbox, &["list"]), "Super+Shift+F6");
    assert_eq!(bind["action"], "workspace.focus");
    assert_eq!(bind["arg"], 7);
    ok(
        &sandbox,
        &[
            "set",
            "Super+F7",
            "--action",
            "window.width",
            "--arg",
            "+10%",
            "--locked",
            "--no-repeat",
            "--cooldown-ms",
            "200",
        ],
    );
    let bind = entry(&ok(&sandbox, &["list"]), "Super+F7");
    assert_eq!(bind["arg"], "+10%");
    assert_eq!(bind["locked"], true);
    assert_eq!(bind["repeat"], false);
    assert_eq!(bind["cooldown_ms"], 200);
}

#[test]
fn set_the_same_bind_again_changes_nothing() {
    let sandbox = Sandbox::new();
    ok(&sandbox, &["set", "Super+F5", "--", "firefox"]);
    let report = ok(&sandbox, &["set", "Super+F5", "--", "firefox"]);
    assert_eq!(report["changes"], json!([]));
    assert_eq!(report["generation"], Value::Null);
}

#[test]
fn set_dry_run_writes_nothing() {
    let sandbox = Sandbox::new();
    let report = ok(&sandbox, &["set", "Super+F5", "--dry-run", "--", "firefox"]);
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["changes"][0]["key"], "wm.bind.Super+F5");
    assert_eq!(report["generation"], Value::Null);
    assert!(user_file(&sandbox).is_none());
    assert!(generated(&sandbox).is_empty());
}

#[test]
fn set_with_a_bad_chord_or_without_what_to_run_is_input_invalid() {
    let sandbox = Sandbox::new();
    for arguments in [
        &["set", "Mod+F5", "--", "firefox"][..],
        &["set", "Super+F5"][..],
        &["set", "Super+F5", "--action", "no.such.action"][..],
        &[
            "set",
            "Super+F5",
            "--action",
            "window.close",
            "--",
            "firefox",
        ][..],
        &["set", "Super+F5", "--action", "workspace.focus"][..],
    ] {
        let output = keys(&sandbox, arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert_json_error(&output, &catalog(), "input.invalid");
    }
    assert!(user_file(&sandbox).is_none());
}

#[test]
fn unset_takes_a_default_away() {
    let sandbox = Sandbox::new();
    ok(&sandbox, &["set", "Super+F5", "--", "firefox"]);
    let report = ok(&sandbox, &["unset", "Super+Q"]);
    assert_eq!(report["changes"][0]["key"], "wm.bind.Super+Q");
    let bind = entry(&ok(&sandbox, &["list"]), "Super+Q");
    assert_eq!(bind["off"], true);
    assert_eq!(bind["layer"], "user");
    assert_eq!(
        bind["action"], "window.close",
        "the list says what was turned off"
    );
    assert!(!generated(&sandbox).contains("Mod+Q "));
}

#[test]
fn reset_one_chord_brings_the_default_back() {
    let sandbox = Sandbox::new();
    ok(&sandbox, &["unset", "Super+Q"]);
    ok(&sandbox, &["set", "Super+F5", "--", "firefox"]);
    ok(&sandbox, &["reset", "Super+Q"]);
    let listing = ok(&sandbox, &["list"]);
    assert_eq!(entry(&listing, "Super+Q")["layer"], "default");
    assert_eq!(entry(&listing, "Super+Q")["off"], false);
    assert_eq!(entry(&listing, "Super+F5")["layer"], "user");
    assert!(generated(&sandbox).contains("Mod+Q "));
}

#[test]
fn reset_all_drops_every_user_bind() {
    let sandbox = Sandbox::new();
    ok(&sandbox, &["set", "Super+F5", "--", "firefox"]);
    ok(&sandbox, &["unset", "Super+Q"]);
    let report = ok(&sandbox, &["reset"]);
    assert!(!report["changes"].as_array().unwrap().is_empty());
    let listing = ok(&sandbox, &["list"]);
    assert_eq!(listing["binds"].as_array().unwrap().len(), 93);
    assert!(!generated(&sandbox).contains("Mod+F5"));
    let again = ok(&sandbox, &["reset"]);
    assert_eq!(again["changes"], json!([]));
}

#[test]
fn conflicts_name_what_the_user_covers_and_what_the_compositor_keeps() {
    let sandbox = Sandbox::new();
    assert_eq!(ok(&sandbox, &["conflicts"])["conflicts"], json!([]));
    ok(&sandbox, &["set", "Super+Return", "--", "foot"]);
    ok(&sandbox, &["unset", "Super+Q"]);
    ok(&sandbox, &["set", "Super+F5", "--", "firefox"]);
    ok(&sandbox, &["set", "Alt+Tab", "--", "firefox"]);
    let found = ok(&sandbox, &["conflicts"]);
    let conflicts = found["conflicts"].as_array().unwrap();
    let kind = |chord: &str| {
        conflicts
            .iter()
            .find(|conflict| conflict["chord"] == chord)
            .map(|conflict| conflict["kind"].clone())
    };
    assert_eq!(kind("Super+Return"), Some(json!("replaces_default")));
    assert_eq!(kind("Super+Q"), Some(json!("turns_off_default")));
    assert_eq!(kind("Alt+Tab"), Some(json!("compositor")));
    assert_eq!(kind("Super+F5"), None);
}

#[test]
fn a_failed_generation_puts_the_users_file_back_byte_for_byte() {
    let sandbox = Sandbox::new();
    let earlier = "# mine\n\n[bind.\"Super+F9\"]\ncommand   = [ \"htop\" ]\n";
    sandbox.put_in_home(USER_WM_TOML, earlier);
    sandbox.put(GREETER, "schema = 1\nwm = \"hyprland\"\n");
    for arguments in [
        &["set", "Super+F5", "--", "firefox"][..],
        &["unset", "Super+Q"][..],
        &["reset", "Super+F9"][..],
        &["reset"][..],
    ] {
        let output = keys(&sandbox, arguments);
        assert_eq!(output.status.code(), Some(6), "{arguments:?}");
        assert_json_error(&output, &catalog(), "module.deferred");
        assert_eq!(user_file(&sandbox).as_deref(), Some(earlier.as_bytes()));
    }
    assert!(generated(&sandbox).is_empty());
}

#[test]
fn a_failed_generation_leaves_no_file_where_there_was_none() {
    let sandbox = Sandbox::new();
    sandbox.put(GREETER, "schema = 1\nwm = \"hyprland\"\n");
    let output = keys(&sandbox, &["set", "Super+F5", "--", "firefox"]);
    assert_eq!(output.status.code(), Some(6));
    assert!(user_file(&sandbox).is_none());
}

#[test]
fn schema_keys() {
    let sandbox = Sandbox::new();
    let document = assert_json_ok(&sandbox.rachi(&["schema", "keys"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_keys", document);
}
