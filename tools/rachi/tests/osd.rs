//! `rachi osd emit` (a test publisher, absent from the help) and `rachi schema osd` through the
//! binary: the service lives in a temporary session directory and is asked over its socket.

mod common;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use common::Sandbox;
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use rachi_ipc::client::Client;
use serde_json::{Value, json};

const HOLD: &str = "2500";

fn rachi(session: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
    command
        .env("XDG_RUNTIME_DIR", session)
        .env("HOME", session)
        .stdin(Stdio::null());
    command
}

fn emit(session: &Path, arguments: &[&str]) -> Child {
    rachi(session)
        .args(["osd", "emit", "--hold-ms", HOLD])
        .args(arguments)
        .arg("--json")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

fn wait_for_socket(session: &Path) -> std::path::PathBuf {
    let socket = session.join("rachi/osd.sock");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !socket.exists() {
        assert!(
            Instant::now() < deadline,
            "the test publisher did not serve"
        );
        thread::sleep(Duration::from_millis(20));
    }
    socket
}

#[test]
fn a_subscriber_gets_the_emitted_event_as_state() {
    let session = tempfile::tempdir().unwrap();
    let child = emit(
        session.path(),
        &["volume", "42", "--muted", "--device", "hdmi"],
    );
    let mut client = Client::connect(&wait_for_socket(session.path())).unwrap();
    assert_eq!(client.hello().service, "osd");
    let subscribed = client.subscribe(&["osd.*"]).unwrap();
    assert_eq!(
        subscribed.state["osd.event"],
        json!({
            "volume": { "type": "volume", "level": 42, "muted": true, "device": "hdmi" },
            "brightness": null,
            "layout": null,
        })
    );
    let output = child.wait_with_output().unwrap();
    let data = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(data["dry_run"], false);
    assert_eq!(data["event"]["type"], "volume");
}

#[test]
fn layout_and_brightness_are_emitted_too() {
    let session = tempfile::tempdir().unwrap();
    let child = emit(session.path(), &["layout", "ru", "RU"]);
    let mut client = Client::connect(&wait_for_socket(session.path())).unwrap();
    let subscribed = client.subscribe(&["osd.event"]).unwrap();
    assert_eq!(
        subscribed.state["osd.event"]["layout"],
        json!({ "type": "layout", "name": "ru", "short": "RU" })
    );
    child.wait_with_output().unwrap();

    let output = rachi(session.path())
        .args(["osd", "emit", "--dry-run", "brightness", "30", "--json"])
        .output()
        .unwrap();
    let data = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(
        data["event"],
        json!({ "type": "brightness", "level": 30, "device": null })
    );
    assert_eq!(data["dry_run"], true);
}

#[test]
fn dry_run_serves_nothing() {
    let session = tempfile::tempdir().unwrap();
    let output = rachi(session.path())
        .args(["osd", "emit", "--dry-run", "volume", "10", "--json"])
        .output()
        .unwrap();
    assert_json_ok(&output, ExitCode::Ok);
    assert!(!session.path().join("rachi/osd.sock").exists());
}

#[test]
fn a_level_above_one_hundred_is_input_invalid() {
    let session = tempfile::tempdir().unwrap();
    let output = rachi(session.path())
        .args(["osd", "emit", "volume", "101", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_json_error(&output, &common::catalog(), "input.invalid");
}

#[test]
fn the_test_publisher_is_not_in_the_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_rachi"))
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(
        !help
            .lines()
            .any(|line| line.trim_start().starts_with("osd"))
    );
}

#[test]
fn schema_osd() {
    let sandbox = Sandbox::new();
    let document: Value = assert_json_ok(&sandbox.rachi(&["schema", "osd"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_osd", document);
}
