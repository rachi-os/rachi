//! `rachi bar *` through the binary: the answer without a bar.

mod common;

use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_error;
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

#[test]
fn a_shell_with_the_bar_is_deferred_until_the_bar_is_written() {
    let sandbox = Sandbox::new();
    shell_module(&sandbox, "rachi", &["shell.bar", "shell.lock"]);
    let output = sandbox.rachi(&["bar", "reset"]);
    let envelope = assert_json_error(&output, &catalog(), "module.deferred");
    assert_eq!(envelope.error.code, ExitCode::Unsupported);
    assert_eq!(envelope.error.details["module"], "shell.rachi");
}
