//! `rachi bar *` through the binary: the answer without a bar, and the commands with one.

mod common;

use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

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
    assert_eq!(
        lane(&document, "center"),
        ["media", "date", "timer", "bars"]
    );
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
    data(&sandbox, &["bar", "module", "remove", "layout"]);
    data(&sandbox, &["bar", "module", "remove", "microphone"]);
    data(&sandbox, &["bar", "module", "remove", "battery"]);
    let added = data(
        &sandbox,
        &[
            "bar", "module", "add", "layout", "--lane", "end", "--index", "1",
        ],
    );
    assert_eq!(lane(&added, "end"), ["network", "layout", "volume"]);
    let first = data(
        &sandbox,
        &[
            "bar",
            "module",
            "add",
            "microphone",
            "--lane",
            "end",
            "--index",
            "0",
        ],
    );
    assert_eq!(lane(&first, "end")[0], "microphone");
    let last = data(
        &sandbox,
        &["bar", "module", "add", "battery", "--lane", "end"],
    );
    assert_eq!(lane(&last, "end").last().unwrap(), "battery");
    let moved = data(
        &sandbox,
        &[
            "bar",
            "module",
            "move",
            "microphone",
            "--lane",
            "end",
            "--index",
            "2",
        ],
    );
    assert_eq!(
        lane(&moved, "end"),
        ["network", "layout", "microphone", "volume", "battery"]
    );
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
    assert_eq!(
        lane(&own, "end"),
        ["microphone", "layout", "network", "volume"]
    );
    let main = data(&sandbox, &["bar", "module", "list"]);
    assert_eq!(
        lane(&main, "end"),
        ["microphone", "layout", "network", "volume", "battery"]
    );
    let other = data(
        &sandbox,
        &["bar", "module", "list", "--monitor", "HDMI-A-1"],
    );
    assert_eq!(
        lane(&other, "end"),
        ["microphone", "layout", "network", "volume", "battery"]
    );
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
        &["bar", "module", "remove", "volume", "--monitor", "HDMI-A-1"],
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
    assert_eq!(
        lane(&reset, "end"),
        ["microphone", "layout", "network", "volume", "battery"]
    );
    let text = bar_file(&sandbox);
    assert!(!text.contains("DP-1"), "{text}");
    assert!(text.contains("HDMI-A-1"), "{text}");
    assert!(text.contains("position"), "{text}");
    let main = data(&sandbox, &["bar", "module", "list"]);
    assert!(!lane(&main, "center").contains(&"clock".to_owned()));
    let other = data(
        &sandbox,
        &["bar", "module", "list", "--monitor", "HDMI-A-1"],
    );
    assert_eq!(
        lane(&other, "end"),
        ["microphone", "layout", "network", "battery"]
    );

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
        &["bar", "module", "remove", "volume", "--monitor", "DP-1"],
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
        "drag a module within its island",
        &[
            "bar", "module", "move", "clock", "--lane", "center", "--index", "0",
        ],
    ),
    (
        "switch a module off",
        &["bar", "module", "remove", "volume"],
    ),
    (
        "switch a module on",
        &["bar", "module", "add", "volume", "--lane", "end"],
    ),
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
    assert_eq!(
        lane(&listed, "end"),
        ["microphone", "layout", "network", "volume", "battery"]
    );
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
        &["bar", "module", "remove", "volume", "--monitor", "DP-1"],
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

#[test]
fn where_a_notification_pops_is_a_setting_of_the_bar() {
    let sandbox = a_machine_with_a_bar();
    let before = data(&sandbox, &["bar", "show"]);
    assert_eq!(before["resolved"]["look"]["notifications"], "center");
    assert_eq!(before["resolved"]["lanes"]["start"][1], "notifications");
    for placement in ["island", "cards", "center"] {
        let set = data(&sandbox, &["bar", "set", "notifications", placement]);
        assert_eq!(set["resolved"]["look"]["notifications"], placement);
        assert_eq!(set["resolved"]["warnings"], serde_json::json!([]));
    }
    let output = sandbox.rachi(&["bar", "set", "notifications", "corner"]);
    assert_json_error(&output, &catalog(), "input.invalid");
    data(&sandbox, &["bar", "set", "notifications", "island"]);
    let fixed = data(&sandbox, &["bar", "preset", "fixed"]);
    assert_eq!(fixed["resolved"]["look"]["notifications"], "cards");
    assert_eq!(fixed["resolved"]["warnings"][0]["key"], "bar.notifications");
    data(&sandbox, &["bar", "reset", "notifications"]);
    let quiet = data(&sandbox, &["bar", "show"]);
    assert_eq!(quiet["resolved"]["look"]["notifications"], "cards");
    assert_eq!(quiet["resolved"]["warnings"], serde_json::json!([]));
}

fn refusal(sandbox: &Sandbox, arguments: &[&str]) -> String {
    let output = sandbox.rachi(arguments);
    assert!(!output.stdout.is_empty(), "{arguments:?}: {output:?}");
    assert_json_error(&output, &catalog(), "input.invalid")
        .error
        .message
}

/// M9 T85: the lanes are the modules the shell has, by the names it gives them.
#[test]
fn the_base_names_the_modules_of_the_shell() {
    let sandbox = a_machine_with_a_bar();
    let listed = data(&sandbox, &["bar", "module", "list"]);
    assert_eq!(
        lane(&listed, "start"),
        ["workspaces", "notifications", "agentsUsage", "agentsReset"]
    );
    assert_eq!(
        lane(&listed, "center"),
        ["media", "clock", "date", "timer", "bars"]
    );
    assert_eq!(
        lane(&listed, "end"),
        ["microphone", "layout", "network", "volume", "battery"]
    );
}

/// M9 T85: no command promises a place the shell does not give. A module is ordered within its island
/// (D-007); another island, another lane and a module the bar does not have are refused, and nothing is
/// written.
#[test]
fn a_module_moves_within_its_island_and_nowhere_else() {
    let sandbox = a_machine_with_a_bar();
    let moved = data(
        &sandbox,
        &[
            "bar", "module", "move", "volume", "--lane", "end", "--index", "0",
        ],
    );
    assert_eq!(
        lane(&moved, "end"),
        ["volume", "microphone", "layout", "network", "battery"]
    );
    let swapped = data(
        &sandbox,
        &[
            "bar",
            "module",
            "move",
            "agentsReset",
            "--lane",
            "start",
            "--index",
            "2",
        ],
    );
    assert_eq!(
        lane(&swapped, "start"),
        ["workspaces", "notifications", "agentsReset", "agentsUsage"]
    );
    let written = bar_file(&sandbox);

    let lane_refused = refusal(
        &sandbox,
        &["bar", "module", "move", "clock", "--lane", "end"],
    );
    assert!(lane_refused.contains("`center`"), "{lane_refused}");
    let island_refused = refusal(
        &sandbox,
        &[
            "bar",
            "module",
            "move",
            "agentsUsage",
            "--lane",
            "start",
            "--index",
            "0",
        ],
    );
    assert!(island_refused.contains("island"), "{island_refused}");
    let unknown = refusal(&sandbox, &["bar", "module", "add", "tray", "--lane", "end"]);
    assert!(unknown.contains("not a module of the bar"), "{unknown}");
    assert_eq!(bar_file(&sandbox), written, "a refusal writes nothing");

    let removed = data(&sandbox, &["bar", "module", "remove", "layout"]);
    assert!(!lane(&removed, "end").contains(&"layout".to_owned()));
    refusal(
        &sandbox,
        &["bar", "module", "add", "layout", "--lane", "start"],
    );
    let back = data(
        &sandbox,
        &[
            "bar", "module", "add", "layout", "--lane", "end", "--index", "1",
        ],
    );
    assert_eq!(
        lane(&back, "end"),
        ["volume", "layout", "microphone", "network", "battery"]
    );
}

/// M9 T85: the background and its opacity are drawn by the strip and the floating bar. The islands are black
/// capsules (D-007) and say so; blur under the bar is not made yet, so `glass` says so on every bar.
#[test]
fn background_and_opacity_are_honoured_or_said_to_be_ignored() {
    let sandbox = a_machine_with_a_bar();
    let on_islands = data(&sandbox, &["bar", "set", "opacity", "0.5"]);
    let warnings = on_islands["resolved"]["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0]["key"], "bar.opacity");
    assert_eq!(on_islands["resolved"]["look"]["opacity"], 0.9);

    let floating = data(&sandbox, &["bar", "preset", "floating"]);
    assert_eq!(floating["resolved"]["warnings"], json!([]));
    assert_eq!(floating["resolved"]["look"]["opacity"], 0.5);
    let opaque = data(&sandbox, &["bar", "set", "background", "opaque"]);
    assert_eq!(opaque["resolved"]["warnings"], json!([]));
    assert_eq!(opaque["resolved"]["look"]["background"], "opaque");

    let glass = data(&sandbox, &["bar", "set", "background", "glass"]);
    assert_eq!(glass["resolved"]["warnings"][0]["key"], "bar.background");
    assert_eq!(glass["resolved"]["look"]["background"], "clear");
    let beyond = data(&sandbox, &["bar", "set", "opacity", "7"]);
    let keys: Vec<&str> = beyond["resolved"]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|warning| warning["key"].as_str().unwrap())
        .collect();
    assert!(keys.contains(&"bar.opacity"), "{keys:?}");
    assert_eq!(beyond["resolved"]["look"]["opacity"], 0.9);
}

/// M9 T85: the override of a monitor reaches the shell: `show` gives the lanes of every monitor that has one.
#[test]
fn show_gives_the_lanes_of_a_monitor_with_an_override() {
    let sandbox = a_machine_with_a_bar();
    data(
        &sandbox,
        &["bar", "module", "remove", "battery", "--monitor", "DP-1"],
    );
    let shown = data(&sandbox, &["bar", "show"]);
    assert_eq!(
        shown["monitors"]["DP-1"]["end"],
        json!(["microphone", "layout", "network", "volume"])
    );
    assert_eq!(shown["monitors"].as_object().unwrap().len(), 1);
    assert_eq!(lane(&shown, "end").len(), 5);
}

const HAND_MADE: &str = r#"edits = [
    { op = "add", id = "tray", lane = "end" },
    { op = "remove", id = "sound" },
    { op = "move", id = "clock", lane = "end" },
    { op = "move", id = "date", lane = "center" },
]

[monitor."DP-1"]
edits = [{ op = "move", id = "agentsUsage", lane = "start" }]
"#;

/// A layer written by hand, or left by a release whose bar had other modules: `show` gives the lanes
/// the shell draws and names every edit it leaves out, the monitors' own too.
#[test]
fn show_names_every_edit_the_shell_does_not_draw() {
    let sandbox = a_machine_with_a_bar();
    sandbox.put_in_home(".config/rachi/bar.toml", HAND_MADE);

    let shown = data(&sandbox, &["bar", "show"]);
    let keys: Vec<&str> = shown["resolved"]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|warning| warning["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "bar.edits[0]",
            "bar.edits[1]",
            "bar.edits[2]",
            "bar.monitor.DP-1.edits[0]"
        ]
    );
    assert_eq!(
        lane(&shown, "center"),
        ["date", "media", "clock", "timer", "bars"]
    );
    assert_eq!(
        lane(&shown, "end"),
        ["microphone", "layout", "network", "volume", "battery"]
    );
    assert_eq!(
        shown["monitors"]["DP-1"]["start"],
        json!(["workspaces", "notifications", "agentsUsage", "agentsReset"])
    );

    let plain = sandbox.rachi_plain(&["bar", "module", "list"]);
    let text = String::from_utf8_lossy(&plain.stdout).into_owned();
    assert!(
        text.contains("warning: `bar.edits[0]` is ignored: the bar has no module `tray`"),
        "{text}"
    );
}

/// An ignored edit in the file does not stand in the way of the next command, and the command still
/// refuses what the shell would not draw.
#[test]
fn a_command_over_a_hand_made_layer_judges_only_its_own_edit() {
    let sandbox = a_machine_with_a_bar();
    sandbox.put_in_home(".config/rachi/bar.toml", HAND_MADE);

    let removed = data(&sandbox, &["bar", "module", "remove", "timer"]);
    assert_eq!(lane(&removed, "center"), ["date", "media", "clock", "bars"]);
    let written = bar_file(&sandbox);
    let refused = refusal(
        &sandbox,
        &["bar", "module", "move", "clock", "--lane", "end"],
    );
    assert!(refused.contains("`center`"), "{refused}");
    assert_eq!(bar_file(&sandbox), written);
}
