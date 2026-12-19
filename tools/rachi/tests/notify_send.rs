//! `rachi notify send` through the binary, against a server on a private bus (never the session's).

mod common;

use common::notify_bus::World;
use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

const FULL: &[&str] = &["actions", "body", "body-markup"];

fn sent(world: &World, arguments: &[&str]) -> Value {
    assert_json_ok(&world.rachi(arguments), ExitCode::Ok)
}

fn refused(world: &World, arguments: &[&str]) {
    let output = world.rachi(arguments);
    assert_eq!(output.status.code(), Some(2), "{arguments:?}: {output:?}");
    assert_json_error(&output, &catalog(), "input.invalid");
    assert!(world.calls().is_empty(), "nothing is sent on bad input");
}

#[test]
fn send_gives_id_and_sends_the_plain_call() {
    let world = World::with_capabilities(FULL);
    let answer = sent(&world, &["Build done", "all green"]);
    assert_eq!(answer["id"], 1);
    assert_eq!(answer["replaced"], false);
    assert_eq!(answer["ignored"], json!([]));
    assert_eq!(answer["dry_run"], false);
    let calls = world.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].app, "rachi");
    assert_eq!(calls[0].summary, "Build done");
    assert_eq!(calls[0].body, "all green");
    assert_eq!(calls[0].replaces_id, 0);
    assert_eq!(calls[0].expire_timeout, -1);
    assert_eq!(calls[0].hints, json!({}));
}

#[test]
fn body_is_escaped_when_the_server_names_body_markup() {
    let world = World::with_capabilities(FULL);
    sent(&world, &["s", "a < b & c > d <b>x</b>"]);
    assert_eq!(
        world.calls()[0].body,
        "a &lt; b &amp; c &gt; d &lt;b&gt;x&lt;/b&gt;"
    );
}

#[test]
fn body_stays_as_typed_when_the_server_has_no_body_markup() {
    let world = World::with_capabilities(&["body"]);
    sent(&world, &["s", "a < b & c"]);
    assert_eq!(world.calls()[0].body, "a < b & c");
}

#[test]
fn a_server_with_no_capabilities_gets_the_call_and_actions_are_ignored() {
    let world = World::with_capabilities(&[]);
    let answer = sent(&world, &["s", "b", "--action", "open=Open"]);
    assert_eq!(answer["ignored"], json!(["actions"]));
    assert_eq!(world.calls()[0].actions, ["open", "Open"]);
}

#[test]
fn actions_are_not_ignored_by_a_server_that_has_them() {
    let world = World::with_capabilities(FULL);
    let answer = sent(&world, &["s", "--action", "a=A", "--action", "b=B=C"]);
    assert_eq!(answer["ignored"], json!([]));
    assert_eq!(world.calls()[0].actions, ["a", "A", "b", "B=C"]);
}

#[test]
fn app_icon_urgency_and_expire_go_as_asked() {
    let world = World::with_capabilities(FULL);
    sent(
        &world,
        &[
            "s",
            "--app",
            "backup",
            "--icon",
            "drive",
            "--urgency",
            "critical",
            "--expire",
            "5000",
        ],
    );
    let call = &world.calls()[0];
    assert_eq!(call.app, "backup");
    assert_eq!(call.icon, "drive");
    assert_eq!(call.hints, json!({"urgency": {"byte": 2}}));
    assert_eq!(call.expire_timeout, 5000);
    sent(&world, &["s", "--urgency", "low", "--expire", "never"]);
    let call = &world.calls()[1];
    assert_eq!(call.hints, json!({"urgency": {"byte": 0}}));
    assert_eq!(call.expire_timeout, 0);
}

#[test]
fn value_then_replace_keeps_the_id() {
    let world = World::with_capabilities(FULL);
    let first = sent(&world, &["Copy", "--value", "10"]);
    assert_eq!(first["id"], 1);
    assert_eq!(first["replaced"], false);
    let second = sent(&world, &["Copy", "--replace", "1", "--value", "100"]);
    assert_eq!(second["id"], 1);
    assert_eq!(second["replaced"], true);
    let calls = world.calls();
    assert_eq!(calls[0].hints, json!({"value": {"int32": 10}}));
    assert_eq!(calls[1].replaces_id, 1);
    assert_eq!(calls[1].hints, json!({"value": {"int32": 100}}));
}

#[test]
fn hints_are_typed() {
    let world = World::with_capabilities(FULL);
    sent(
        &world,
        &[
            "s",
            "--hint",
            "transient:bool:true",
            "--hint",
            "count:int:7",
            "--hint",
            "category:string:email: new",
        ],
    );
    assert_eq!(
        world.calls()[0].hints,
        json!({"transient": true, "count": {"int32": 7}, "category": "email: new"})
    );
}

#[test]
fn dry_run_sends_nothing_and_shows_what_would_go() {
    let world = World::with_capabilities(&[]);
    let answer = sent(
        &world,
        &["s", "a < b", "--value", "5", "--action", "k=L", "--dry-run"],
    );
    assert!(world.calls().is_empty());
    assert_eq!(answer["dry_run"], true);
    assert_eq!(answer["id"], Value::Null);
    assert_eq!(answer["ignored"], json!(["actions"]));
    assert_eq!(answer["would_send"]["summary"], "s");
    assert_eq!(answer["would_send"]["body"], "a < b");
    assert_eq!(answer["would_send"]["hints"]["value"], 5);
}

#[test]
fn dry_run_shows_the_escaped_body() {
    let world = World::with_capabilities(FULL);
    let answer = sent(&world, &["s", "a < b", "--dry-run"]);
    assert_eq!(answer["would_send"]["body"], "a &lt; b");
}

#[test]
fn bad_input_is_code_2_and_nothing_is_sent() {
    let world = World::with_capabilities(FULL);
    for arguments in [
        &["s", "--value", "101"][..],
        &["s", "--value", "-1"],
        &["s", "--value", "ten"],
        &["s", "--expire", "soon"],
        &["s", "--expire", "0"],
        &["s", "--action", "no-equals"],
        &["s", "--action", "=label"],
        &["s", "--hint", "x:float:1"],
        &["s", "--hint", "x:int:many"],
        &["s", "--hint", "x:bool:maybe"],
        &["s", "--hint", "no-type"],
        &["s", "--hint", "urgency:int:1"],
        &["s", "--hint", "value:int:1"],
        &["s", "--replace", "0"],
    ] {
        refused(&world, arguments);
    }
    let output = world.rachi(&["s", "--urgency", "loud"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn no_server_on_the_bus_is_code_6() {
    let world = World::without_server();
    let output = world.rachi(&["s", "b"]);
    assert_eq!(output.status.code(), Some(6), "{output:?}");
    assert_json_error(&output, &catalog(), "notify.no_server");
}

#[test]
fn no_server_is_code_6_for_a_dry_run_too() {
    let world = World::without_server();
    let output = world.rachi(&["s", "--dry-run"]);
    assert_eq!(output.status.code(), Some(6), "{output:?}");
}

#[test]
fn schema_notify_has_the_send_answer() {
    let sandbox = Sandbox::new();
    let document = assert_json_ok(&sandbox.rachi(&["schema", "notify"]), ExitCode::Ok);
    assert!(document["commands"]["send"].is_object());
}
