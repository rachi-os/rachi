//! `rachi notify list|clear|dnd|dismiss` and `rachi schema notify` through the binary, with the daemon's
//! requests answered on a socket from a state in memory.

mod common;

use common::notify::World;
use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::json;

#[test]
fn list_gives_active_and_recent() {
    let world = World::new();
    let listing = world.ok(&["list"]);
    assert_eq!(listing["dnd"], false);
    assert_eq!(listing["history_count"], 3);
    assert_eq!(
        listing["active"],
        json!([{
            "id": 1, "app": "chat", "summary": "hello", "body": "text",
            "urgency": "critical", "held": false,
        }])
    );
    assert_eq!(listing["recent"].as_array().unwrap().len(), 2);
    assert_eq!(listing["recent"][0]["reason"], "dismissed");
}

#[test]
fn list_plain_text_names_the_notifications() {
    let world = World::new();
    let output = world.plain(&["list"]);
    assert!(output.contains("hello"), "{output}");
}

#[test]
fn list_without_the_daemon_is_internal_error() {
    let world = World::without_daemon();
    let output = world.rachi(&["list"]);
    assert_eq!(output.status.code(), Some(1));
    assert_json_error(&output, &catalog(), "internal.error");
}

#[test]
fn clear_forgets_the_closed_ones() {
    let world = World::new();
    assert_eq!(
        world.ok(&["clear"]),
        json!({"removed": 2, "dry_run": false})
    );
    assert_eq!(world.ok(&["list"])["history_count"], 1);
}

#[test]
fn clear_dry_run_changes_nothing() {
    let world = World::new();
    assert_eq!(
        world.ok(&["clear", "--dry-run"]),
        json!({"removed": 2, "dry_run": true})
    );
    assert_eq!(world.ok(&["list"])["history_count"], 3);
}

#[test]
fn dnd_without_a_word_reads_it() {
    let world = World::new();
    assert_eq!(
        world.ok(&["dnd"]),
        json!({"dnd": false, "changed": false, "dry_run": false})
    );
}

#[test]
fn dnd_on_and_off() {
    let world = World::new();
    assert_eq!(
        world.ok(&["dnd", "on"]),
        json!({"dnd": true, "changed": true, "dry_run": false})
    );
    assert_eq!(world.ok(&["list"])["dnd"], true);
    assert_eq!(world.ok(&["dnd", "on"])["changed"], false);
    assert_eq!(world.ok(&["dnd", "off"])["dnd"], false);
}

#[test]
fn dnd_dry_run_changes_nothing() {
    let world = World::new();
    assert_eq!(
        world.ok(&["dnd", "on", "--dry-run"]),
        json!({"dnd": true, "changed": true, "dry_run": true})
    );
    assert_eq!(world.ok(&["list"])["dnd"], false);
}

/// For a key binding: one word that turns it over, whatever it was.
#[test]
fn dnd_toggle_turns_it_over() {
    let world = World::new();
    assert_eq!(
        world.ok(&["dnd", "toggle"]),
        json!({"dnd": true, "changed": true, "dry_run": false})
    );
    assert_eq!(world.ok(&["dnd", "toggle"])["dnd"], false);
    assert_eq!(
        world.ok(&["dnd", "toggle", "--dry-run"]),
        json!({"dnd": true, "changed": true, "dry_run": true})
    );
    assert_eq!(world.ok(&["list"])["dnd"], false);
}

#[test]
fn dismiss_closes_one_on_screen_and_says_whether_it_was() {
    let world = World::new();
    assert_eq!(
        world.ok(&["dismiss", "1", "--dry-run"]),
        json!({"id": 1, "dismissed": true, "dry_run": true})
    );
    assert_eq!(world.ok(&["list"])["active"].as_array().unwrap().len(), 1);
    assert_eq!(
        world.ok(&["dismiss", "1"]),
        json!({"id": 1, "dismissed": true, "dry_run": false})
    );
    assert_eq!(world.ok(&["list"])["active"], json!([]));
    assert_eq!(
        world.ok(&["dismiss", "1"]),
        json!({"id": 1, "dismissed": false, "dry_run": false})
    );
}

/// The newest is the one shown last, not the one with the highest id.
#[test]
fn dismiss_last_closes_the_newest_on_screen() {
    let world = World::with_active(&[(4, 10), (7, 5), (9, 8)], 0);
    assert_eq!(
        world.ok(&["dismiss", "--last", "--dry-run"]),
        json!({"id": 4, "dismissed": true, "dry_run": true})
    );
    assert_eq!(world.ok(&["list"])["active"].as_array().unwrap().len(), 3);
    assert_eq!(
        world.ok(&["dismiss", "--last"]),
        json!({"id": 4, "dismissed": true, "dry_run": false})
    );
    assert_eq!(world.ok(&["dismiss", "--last"])["id"], 9);
    let left = world.ok(&["list"]);
    assert_eq!(left["active"].as_array().unwrap().len(), 1);
    assert_eq!(left["active"][0]["id"], 7);
}

#[test]
fn dismiss_all_closes_everything_on_screen() {
    let world = World::with_active(&[(4, 10), (7, 5), (9, 8)], 2);
    assert_eq!(
        world.ok(&["dismiss", "--all", "--dry-run"]),
        json!({"dismissed": [4, 7, 9], "dry_run": true})
    );
    assert_eq!(world.ok(&["list"])["active"].as_array().unwrap().len(), 3);
    assert_eq!(
        world.ok(&["dismiss", "--all"]),
        json!({"dismissed": [4, 7, 9], "dry_run": false})
    );
    let left = world.ok(&["list"]);
    assert_eq!(left["active"], json!([]));
    assert_eq!(left["history_count"], 2, "the history is not touched");
}

#[test]
fn dismiss_last_and_all_with_nothing_on_screen_succeed() {
    let world = World::with_active(&[], 0);
    assert_eq!(
        world.ok(&["dismiss", "--last"]),
        json!({"id": null, "dismissed": false, "dry_run": false})
    );
    assert_eq!(
        world.ok(&["dismiss", "--all"]),
        json!({"dismissed": [], "dry_run": false})
    );
}

#[test]
fn dismiss_takes_exactly_one_of_id_last_all() {
    let world = World::new();
    for arguments in [
        &["dismiss"][..],
        &["dismiss", "1", "--last"],
        &["dismiss", "1", "--all"],
        &["dismiss", "--last", "--all"],
    ] {
        let output = world.rachi(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert_json_error(&output, &catalog(), "input.invalid");
    }
}

#[test]
fn dnd_of_a_word_that_is_not_on_or_off_is_input_invalid() {
    let world = World::new();
    let output = world.rachi(&["dnd", "maybe"]);
    assert_eq!(output.status.code(), Some(2));
    assert_json_error(&output, &catalog(), "input.invalid");
}

#[test]
fn schema_notify() {
    let sandbox = Sandbox::new();
    let document = assert_json_ok(&sandbox.rachi(&["schema", "notify"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_notify", document);
}
