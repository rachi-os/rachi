//! `rachi snap` through the binary, on snapshots in memory under a temporary
//! root.

mod common;

use common::{Sandbox, USER_UID, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

const COUNTER: &str = "efi/EFI/rachi/bootcount";

fn ok(sandbox: &Sandbox, arguments: &[&str]) -> Value {
    assert_json_ok(&sandbox.rachi(arguments), ExitCode::Ok)
}

fn pinned(sandbox: &Sandbox) -> Value {
    ok(sandbox, &["snap", "list"])["snapshots"][0]["pinned"].clone()
}

/// A system that had its tries and runs from snapshot 4.
fn fallen_back() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.put(
        "etc/mkinitcpio.d/linux.preset",
        "default_uki=\"/efi/EFI/Linux/rachios.efi\"\n",
    );
    sandbox.put(&format!("{COUNTER}/current+0"), "");
    sandbox.put(
        "run/rachi/snapboot",
        "{\"snapshot\":4,\"reason\":\"bootcount\"}",
    );
    sandbox
}

#[test]
fn a_snapshot_is_pinned_and_let_go() {
    let sandbox = Sandbox::new();
    ok(&sandbox, &["tx", "begin"]);
    assert_eq!(pinned(&sandbox), false);

    let asked = ok(&sandbox, &["snap", "pin", "root/1", "--dry-run"]);
    assert_eq!(
        asked,
        json!({"dry_run": true, "id": "root/1", "pinned": true, "changed": true})
    );
    assert_eq!(pinned(&sandbox), false);

    assert_eq!(ok(&sandbox, &["snap", "pin", "root/1"])["changed"], true);
    assert_eq!(pinned(&sandbox), true);
    assert_eq!(ok(&sandbox, &["snap", "pin", "root/1"])["changed"], false);

    assert_eq!(ok(&sandbox, &["snap", "unpin", "root/1"])["changed"], true);
    assert_eq!(pinned(&sandbox), false);
    let listed = ok(&sandbox, &["snap", "list"]);
    assert_eq!(listed["started_from"], Value::Null);
    assert!(
        listed["snapshots"][0]["meta"]["rachi-tx"].is_string(),
        "its other marks stay: {listed}"
    );
}

#[test]
fn a_person_who_is_not_root_sees_the_list_only() {
    let sandbox = fallen_back();
    let before = sandbox.files();
    for arguments in [
        &["snap", "pin", "root/1"][..],
        &["snap", "unpin", "root/1"],
        &["snap", "cancel"],
    ] {
        let output = sandbox.rachi_as(USER_UID, arguments);
        assert_json_error(&output, &catalog(), "auth.required");
    }
    assert_eq!(sandbox.files(), before);
    let output = sandbox.rachi_as(USER_UID, &["snap", "list"]);
    assert_eq!(
        assert_json_ok(&output, ExitCode::Ok)["started_from"],
        json!({"snapshot": 4, "reason": "bootcount"})
    );
}

#[test]
fn cancelling_gives_the_usual_system_its_tries_back() {
    let sandbox = fallen_back();
    let before = sandbox.files();
    let asked = ok(&sandbox, &["snap", "cancel", "--reboot", "--dry-run"]);
    assert_eq!(asked["changed"], true);
    assert_eq!(asked["rebooting"], false);
    assert_eq!(sandbox.files(), before);

    let cancelled = ok(&sandbox, &["snap", "cancel"]);
    assert_eq!(
        cancelled,
        json!({
            "dry_run": false,
            "started_from": {"snapshot": 4, "reason": "bootcount"},
            "changed": true,
            "rebooting": false,
        })
    );
    let full = sandbox.root().join(format!("{COUNTER}/current+3"));
    assert!(full.exists());
    assert!(!sandbox.root().join(format!("{COUNTER}/current+0")).exists());
    assert_eq!(ok(&sandbox, &["snap", "cancel"])["changed"], false);
}

#[test]
fn confirming_makes_the_snapshot_the_usual_system() {
    let sandbox = Sandbox::new();
    ok(&sandbox, &["tx", "begin"]);
    sandbox.put(
        "etc/mkinitcpio.d/linux.preset",
        "default_uki=\"/efi/EFI/Linux/rachios.efi\"\n",
    );
    sandbox.put(&format!("{COUNTER}/current+0"), "");
    sandbox.put(
        "run/rachi/snapboot",
        "{\"snapshot\":1,\"reason\":\"chosen\"}",
    );
    let before = sandbox.files();
    let asked = ok(&sandbox, &["snap", "confirm", "--dry-run"]);
    assert_eq!(
        asked,
        json!({"dry_run": true, "snapshot": "root/1", "changed": true, "rebooting": false})
    );
    assert_eq!(sandbox.files(), before);

    assert_eq!(ok(&sandbox, &["snap", "confirm"])["changed"], true);
    let full = sandbox.root().join(format!("{COUNTER}/current+3"));
    assert!(full.exists());

    // The rollback has asked for the restart; asking again changes no root.
    sandbox.put("run/rachi/reboot-pending", "{}");
    assert_eq!(ok(&sandbox, &["snap", "confirm"])["changed"], false);
}
