//! `rachi kbd` and the layout check of `rachi config validate`, on the xkb data of the fixture
//! of `rachi-xkb` (three layouts) put under the sandbox root, never the host's.

mod common;

use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::Value;

fn sandbox_with_xkb() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.put_xkb_fixture();
    sandbox
}

#[test]
fn kbd_list_json() {
    let sandbox = sandbox_with_xkb();
    let document: Value = assert_json_ok(&sandbox.rachi(&["kbd", "list"]), ExitCode::Ok);
    insta::assert_json_snapshot!("kbd_list", document);
}

#[test]
fn kbd_preview_of_a_fixture_layout() {
    let sandbox = sandbox_with_xkb();
    let document: Value = assert_json_ok(&sandbox.rachi(&["kbd", "preview", "ru"]), ExitCode::Ok);
    insta::assert_json_snapshot!("kbd_preview_ru", document);
}

#[test]
fn kbd_preview_of_an_unknown_layout_names_it_and_is_invalid_input() {
    let sandbox = sandbox_with_xkb();
    let envelope = assert_json_error(
        &sandbox.rachi(&["kbd", "preview", "xx"]),
        &catalog(),
        "input.invalid",
    );
    assert!(envelope.error.message.contains("\"xx\""));
}

#[test]
fn validate_refuses_an_unknown_layout_in_input_toml() {
    let sandbox = sandbox_with_xkb();
    sandbox.put(
        "etc/rachi/input.toml",
        "schema = 1\n[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"us\", \"xx\"]\n",
    );
    let found = assert_json_ok(
        &sandbox.rachi(&["config", "validate"]),
        ExitCode::ProblemsFound,
    );
    let issues = found["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["file"], "input.toml");
    assert_eq!(issues[0]["key"], "keyboard[0].layouts");
    assert!(issues[0]["message"].as_str().unwrap().contains("\"xx\""));
}

#[test]
fn validate_accepts_known_layouts() {
    let sandbox = sandbox_with_xkb();
    sandbox.put(
        "etc/rachi/input.toml",
        "schema = 1\n[[keyboard]]\nmatch = { vendor = \"046d\", product = \"c52b\" }\nlayouts = [\"us\", \"ru\"]\n",
    );
    let clean = assert_json_ok(&sandbox.rachi(&["config", "validate"]), ExitCode::Ok);
    assert_eq!(clean["issues"].as_array().unwrap().len(), 0);
}

#[test]
fn schema_kbd() {
    let sandbox = Sandbox::new();
    let document: Value = assert_json_ok(&sandbox.rachi(&["schema", "kbd"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_kbd", document);
}
