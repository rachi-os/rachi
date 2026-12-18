//! `rachi bar *` through the binary: the answer without a bar, and the commands with one.

mod common;

use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::Value;

const BAR_COMMANDS: &[&[&str]] = &[
    &["bar", "preset", "compact"],
    &["bar", "position", "top"],
    &["bar", "module", "list"],
    &["bar", "module", "add", "clock", "--lane", "start"],
    &["bar", "module", "remove", "clock"],
    &[
        "bar", "module", "move", "clock", "--lane", "end", "--index", "1",
    ],
    &["bar", "get", "position"],
    &["bar", "set", "position", "top"],
    &["bar", "reset"],
];

fn shell_module(sandbox: &Sandbox, id: &str, caps: &[&str]) {
    sandbox.put(
        &format!("usr/share/rachi/modules/shell/{id}.toml"),
        &format!("id = \"{id}\"\nkind = \"shell\"\ncontract = 1\ncaps = {caps:?}\n"),
    );
    sandbox.put(
        "etc/rachi/modules.toml",
        &format!("schema = 1\nenabled = [\"shell.{id}\"]\n"),
    );
}

#[test]
fn none_bar_commands_are_code_6() {
    let sandbox = Sandbox::new();
    for arguments in BAR_COMMANDS {
        let output = sandbox.rachi(arguments);
        let envelope = assert_json_error(&output, &catalog(), "module.unsupported");
        assert_eq!(envelope.error.code, ExitCode::Unsupported, "{arguments:?}");
        assert_eq!(
            envelope.error.details["module"],
            Value::Null,
            "{arguments:?}"
        );
        assert_eq!(envelope.error.details["cap"], "shell.bar", "{arguments:?}");
    }
}

#[test]
fn an_installed_shell_that_is_not_enabled_is_still_none() {
    let sandbox = Sandbox::new();
    sandbox.put(
        "usr/share/rachi/modules/shell/rachi.toml",
        "id = \"rachi\"\nkind = \"shell\"\ncontract = 1\ncaps = [\"shell.bar\", \"shell.lock\"]\n",
    );
    let output = sandbox.rachi(&["bar", "reset"]);
    let envelope = assert_json_error(&output, &catalog(), "module.unsupported");
    assert_eq!(envelope.error.details["module"], Value::Null);
}

#[test]
fn a_shell_without_the_bar_is_named_in_the_refusal() {
    let sandbox = Sandbox::new();
    shell_module(&sandbox, "other", &["shell.lock"]);
    let output = sandbox.rachi(&["bar", "reset"]);
    let envelope = assert_json_error(&output, &catalog(), "module.unsupported");
    assert_eq!(envelope.error.details["module"], "shell.other");
}

fn a_machine_with_a_bar() -> Sandbox {
    let sandbox = Sandbox::new();
    shell_module(&sandbox, "rachi", &["shell.bar", "shell.lock"]);
    sandbox
}

fn bar_file(sandbox: &Sandbox) -> String {
    std::fs::read_to_string(sandbox.home().join(".config/rachi/bar.toml")).unwrap_or_default()
}

fn data(sandbox: &Sandbox, arguments: &[&str]) -> Value {
    let document = assert_json_ok(&sandbox.rachi(arguments), ExitCode::Ok);
    document.get("data").cloned().unwrap_or(document)
}

fn lane(document: &Value, name: &str) -> Vec<String> {
    document["resolved"]["lanes"][name]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn show_prints_the_bar_and_where_its_modules_listen() {
    let sandbox = a_machine_with_a_bar();
    data(&sandbox, &["bar", "position", "bottom"]);
    let document = data(&sandbox, &["bar", "show"]);
    assert_eq!(document["resolved"]["look"]["preset"], "islands");
    assert_eq!(document["resolved"]["look"]["size"], "m");
    assert_eq!(document["resolved"]["look"]["position"], "bottom");
    let sources = &document["sources"];
    let layout = sources["layout"].as_str().unwrap();
    let expected = sandbox.root().join("run").join("rachi").join("input.sock");
    assert_eq!(layout, expected.to_str().unwrap());
    // The sandbox has no session: the sockets of the session's daemons are not named.
    assert_eq!(sources["desktop"], Value::Null);
    assert_eq!(sources["agents"], Value::Null);
    assert_eq!(sources["notify"], Value::Null);
    let runtime = sandbox.root().join("session");
    let session = sandbox
        .command("0", &["bar", "show", "--json"])
        .env("XDG_RUNTIME_DIR", &runtime)
        .output()
        .expect("rachi starts");
    let document = assert_json_ok(&session, ExitCode::Ok);
    let sources = &document.get("data").unwrap_or(&document)["sources"];
    let socket = |name: &str| runtime.join("rachi").join(name).display().to_string();
    assert_eq!(sources["desktop"], socket("wm.sock"));
    assert_eq!(sources["agents"], socket("agentctl.sock"));
    assert_eq!(sources["notify"], socket("notify.sock"));
    let output = Sandbox::new().rachi(&["bar", "show"]);
    assert_json_error(&output, &catalog(), "module.unsupported");
}

#[test]
fn module_list_prints_the_bar_by_lane() {
    let sandbox = a_machine_with_a_bar();
    let document = data(&sandbox, &["bar", "module", "list"]);
    insta::assert_json_snapshot!("bar_module_list", document);
}

#[test]
fn preset_and_position_write_the_users_layer_and_print_the_bar() {
    let sandbox = a_machine_with_a_bar();
    let preset = data(&sandbox, &["bar", "preset", "floating"]);
    let position = data(&sandbox, &["bar", "position", "bottom"]);
    insta::assert_json_snapshot!("bar_preset_and_position", [preset, position]);
    assert_eq!(
        bar_file(&sandbox),
        "preset = \"floating\"\nposition = \"bottom\"\n"
    );
}

#[test]
fn a_wrong_preset_is_invalid_input() {
    let sandbox = a_machine_with_a_bar();
    let output = sandbox.rachi(&["bar", "preset", "tiled"]);
    assert_json_error(&output, &catalog(), "input.invalid");
    assert_eq!(bar_file(&sandbox), "");
}

#[test]
fn a_dry_run_writes_nothing_and_says_what_it_would() {
    let sandbox = a_machine_with_a_bar();
    let document = data(&sandbox, &["bar", "position", "end", "--dry-run"]);
    assert_eq!(document["dry_run"], true);
    assert_eq!(document["changed"], true);
    assert_eq!(document["changes"][0]["after"], "end");
    assert_eq!(bar_file(&sandbox), "");
    let document = data(&sandbox, &["bar", "module", "remove", "clock", "--dry-run"]);
    assert!(lane(&document, "center").is_empty());
    assert_eq!(bar_file(&sandbox), "");
}

#[test]
fn get_reads_a_key_and_set_changes_it() {
    let sandbox = a_machine_with_a_bar();
    let before = data(&sandbox, &["bar", "get", "size"]);
    assert_eq!(before["entry"]["value"], "m");
    assert_eq!(before["entry"]["layer"], "default");
    data(&sandbox, &["bar", "set", "size", "l"]);
    data(&sandbox, &["bar", "set", "autoHide", "smart"]);
    let after = data(&sandbox, &["bar", "get", "bar.size"]);
    assert_eq!(after["entry"]["value"], "l");
    assert_eq!(after["entry"]["layer"], "user");
    let whole = data(&sandbox, &["bar", "get"]);
    assert_eq!(whole["entry"]["value"]["autoHide"], "smart");
    let output = sandbox.rachi(&["bar", "set", "size", "xl"]);
    assert_json_error(&output, &catalog(), "input.invalid");
    let output = sandbox.rachi(&["bar", "get", "nothing"]);
    assert_json_error(&output, &catalog(), "config.unknown_key");
}

#[test]
fn set_of_an_ignored_setting_warns_and_does_not_fail() {
    let sandbox = a_machine_with_a_bar();
    data(&sandbox, &["bar", "preset", "fixed"]);
    let document = data(&sandbox, &["bar", "set", "inset", "12"]);
    let warnings = document["resolved"]["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["key"], "bar.inset");
    insta::assert_json_snapshot!("bar_set_inset_on_fixed", document);
}

#[test]
fn an_index_is_the_place_in_the_lane_as_shown() {
    let sandbox = a_machine_with_a_bar();
    let added = data(
        &sandbox,
        &[
            "bar", "module", "add", "tray", "--lane", "end", "--index", "1",
        ],
    );
    assert_eq!(lane(&added, "end"), ["network", "tray", "sound", "battery"]);
    let first = data(
        &sandbox,
        &[
            "bar", "module", "add", "mic", "--lane", "end", "--index", "0",
        ],
    );
    assert_eq!(lane(&first, "end")[0], "mic");
    let last = data(&sandbox, &["bar", "module", "add", "vpn", "--lane", "end"]);
    assert_eq!(lane(&last, "end").last().unwrap(), "vpn");
    let moved = data(
        &sandbox,
        &[
            "bar", "module", "move", "mic", "--lane", "start", "--index", "1",
        ],
    );
    assert_eq!(lane(&moved, "start"), ["workspaces", "mic"]);
    assert!(!lane(&moved, "end").contains(&"mic".to_owned()));
    let listed = data(&sandbox, &["bar", "module", "list"]);
    assert_eq!(listed["resolved"]["lanes"], moved["resolved"]["lanes"]);
    insta::assert_snapshot!("bar_file_after_lane_edits", bar_file(&sandbox));
}

#[test]
fn a_module_is_not_added_twice_nor_removed_when_absent() {
    let sandbox = a_machine_with_a_bar();
    let again = sandbox.rachi(&["bar", "module", "add", "clock", "--lane", "end"]);
    assert_json_error(&again, &catalog(), "input.invalid");
    let absent = sandbox.rachi(&["bar", "module", "remove", "tray"]);
    assert_json_error(&absent, &catalog(), "input.invalid");
    let absent = sandbox.rachi(&["bar", "module", "move", "tray", "--lane", "end"]);
    assert_json_error(&absent, &catalog(), "input.invalid");
    assert_eq!(bar_file(&sandbox), "");
}

#[test]
fn a_monitor_has_its_own_override_and_the_main_bar_stays() {
    let sandbox = a_machine_with_a_bar();
    let own = data(
        &sandbox,
        &["bar", "module", "remove", "battery", "--monitor", "DP-1"],
    );
    assert_eq!(own["monitor"], "DP-1");
    assert_eq!(lane(&own, "end"), ["network", "sound"]);
    let main = data(&sandbox, &["bar", "module", "list"]);
    assert_eq!(lane(&main, "end"), ["network", "sound", "battery"]);
    let other = data(
        &sandbox,
        &["bar", "module", "list", "--monitor", "HDMI-A-1"],
    );
    assert_eq!(lane(&other, "end"), ["network", "sound", "battery"]);
    let bad = sandbox.rachi(&["bar", "module", "remove", "clock", "--monitor", "a.b"]);
    assert_json_error(&bad, &catalog(), "input.invalid");
}

#[test]
fn reset_for_one_monitor() {
    let sandbox = a_machine_with_a_bar();
    data(&sandbox, &["bar", "position", "bottom"]);
    data(
        &sandbox,
        &["bar", "module", "remove", "battery", "--monitor", "DP-1"],
    );
    data(
        &sandbox,
        &["bar", "module", "remove", "sound", "--monitor", "HDMI-A-1"],
    );
    data(&sandbox, &["bar", "module", "remove", "clock"]);

    let dry = data(
        &sandbox,
        &["bar", "reset", "--monitor", "DP-1", "--dry-run"],
    );
    assert_eq!(dry["changed"], true);
    assert!(bar_file(&sandbox).contains("DP-1"));

    let reset = data(&sandbox, &["bar", "reset", "--monitor", "DP-1"]);
    assert_eq!(reset["monitor"], "DP-1");
    assert_eq!(lane(&reset, "end"), ["network", "sound", "battery"]);
    let text = bar_file(&sandbox);
    assert!(!text.contains("DP-1"), "{text}");
    assert!(text.contains("HDMI-A-1"), "{text}");
    assert!(text.contains("position"), "{text}");
    let main = data(&sandbox, &["bar", "module", "list"]);
    assert!(lane(&main, "center").is_empty());
    let other = data(
        &sandbox,
        &["bar", "module", "list", "--monitor", "HDMI-A-1"],
    );
    assert_eq!(lane(&other, "end"), ["network", "battery"]);

    let nothing = data(&sandbox, &["bar", "reset", "--monitor", "DP-1"]);
    assert_eq!(nothing["changed"], false);
    insta::assert_snapshot!("bar_file_after_monitor_reset", text);
}

#[test]
fn reset_of_a_key_and_of_everything() {
    let sandbox = a_machine_with_a_bar();
    data(&sandbox, &["bar", "position", "bottom"]);
    data(&sandbox, &["bar", "preset", "rail"]);
    data(&sandbox, &["bar", "module", "remove", "clock"]);
    data(
        &sandbox,
        &["bar", "module", "remove", "sound", "--monitor", "DP-1"],
    );
    data(&sandbox, &["bar", "reset", "position"]);
    let text = bar_file(&sandbox);
    assert!(
        !text.contains("position") && text.contains("preset"),
        "{text}"
    );
    data(&sandbox, &["bar", "reset"]);
    assert_eq!(bar_file(&sandbox), "");
    let output = sandbox.rachi(&["bar", "reset", "nothing"]);
    assert_json_error(&output, &catalog(), "config.unknown_key");
    let both = sandbox.rachi(&["bar", "reset", "position", "--monitor", "DP-1"]);
    assert_json_error(&both, &catalog(), "input.invalid");
}

/// What the bar editor of the Hub does (05.10, "Редактор бара"), each as the command that does it.
const EDITOR_ACTIONS: &[(&str, &[&str])] = &[
    ("choose an archetype", &["bar", "preset", "floating"]),
    ("put the bar on an edge", &["bar", "position", "start"]),
    ("set a parameter: density", &["bar", "set", "size", "s"]),
    (
        "set a parameter: background",
        &["bar", "set", "background", "opaque"],
    ),
    (
        "set a parameter: opacity",
        &["bar", "set", "opacity", "0.8"],
    ),
    (
        "set a parameter: auto-hide",
        &["bar", "set", "autoHide", "always"],
    ),
    ("set a parameter: inset", &["bar", "set", "inset", "8"]),
    ("set a parameter: radius", &["bar", "set", "radius", "10"]),
    (
        "set a parameter: gap between segments",
        &["bar", "set", "segmentGap", "4"],
    ),
    ("set a parameter: scale", &["bar", "set", "scale", "1.25"]),
    (
        "switch a module on",
        &["bar", "module", "add", "tray", "--lane", "end"],
    ),
    (
        "drag a module between lanes",
        &[
            "bar", "module", "move", "clock", "--lane", "end", "--index", "0",
        ],
    ),
    ("switch a module off", &["bar", "module", "remove", "sound"]),
    (
        "override the modules of one monitor",
        &["bar", "module", "remove", "battery", "--monitor", "DP-1"],
    ),
    ("read the lanes", &["bar", "module", "list"]),
    ("read a setting", &["bar", "get", "preset"]),
    (
        "drop one monitor's override",
        &["bar", "reset", "--monitor", "DP-1"],
    ),
    ("drop the user's layer", &["bar", "reset"]),
];

#[test]
fn cli_parity_every_editor_action_has_a_command() {
    let sandbox = a_machine_with_a_bar();
    for (action, arguments) in EDITOR_ACTIONS {
        let output = sandbox.rachi(arguments);
        let document = assert_json_ok(&output, ExitCode::Ok);
        let printed = document.get("data").unwrap_or(&document);
        assert!(
            printed["resolved"]["lanes"].is_object(),
            "`{action}` did not print the bar: {document}"
        );
        let writes = arguments[1] != "get" && arguments.get(2) != Some(&"list");
        if writes {
            assert_eq!(printed["changed"], true, "`{action}` changed nothing");
        }
    }
    let listed = data(&sandbox, &["bar", "module", "list"]);
    assert_eq!(lane(&listed, "end"), ["network", "sound", "battery"]);
}

#[test]
fn the_schema_of_the_bar_has_the_output_of_the_commands() {
    let sandbox = Sandbox::new();
    let document = data(&sandbox, &["schema", "bar"]);
    assert!(document["output"].is_object());
    insta::assert_json_snapshot!("schema_bar", document);
}

#[test]
fn the_last_override_of_a_monitor_takes_its_tables_with_it() {
    let sandbox = a_machine_with_a_bar();
    data(
        &sandbox,
        &["bar", "module", "remove", "sound", "--monitor", "DP-1"],
    );
    data(&sandbox, &["bar", "reset", "--monitor", "DP-1"]);
    assert_eq!(bar_file(&sandbox), "");
}

#[test]
fn one_central_island_is_a_setting_of_the_bar() {
    let sandbox = a_machine_with_a_bar();
    let before = data(&sandbox, &["bar", "show"]);
    assert_eq!(before["resolved"]["look"]["islands"], "small");
    let set = data(&sandbox, &["bar", "set", "islands", "one"]);
    assert_eq!(set["resolved"]["look"]["islands"], "one");
    assert_eq!(set["resolved"]["warnings"], serde_json::json!([]));
    assert_eq!(bar_file(&sandbox), "islands = \"one\"\n");
    assert_eq!(
        data(&sandbox, &["bar", "show"])["resolved"]["look"]["islands"],
        "one"
    );
    let output = sandbox.rachi(&["bar", "set", "islands", "two"]);
    assert_json_error(&output, &catalog(), "input.invalid");
    let fixed = data(&sandbox, &["bar", "preset", "fixed"]);
    assert_eq!(fixed["resolved"]["look"]["islands"], "small");
    assert_eq!(fixed["resolved"]["warnings"][0]["key"], "bar.islands");
    data(&sandbox, &["bar", "reset", "islands"]);
    assert_eq!(bar_file(&sandbox), "preset = \"fixed\"\n");
}
