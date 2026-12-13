//! The loop of the bridge on in-memory lines and a throwaway niri socket; never the host's niri.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use rachi_niri_bridge::{NiriCompositor, NiriSocket, server};
use serde_json::Value;

/// Answers each connection with the next scripted reply.
fn fake_niri(path: &Path, replies: Vec<&'static str>) -> JoinHandle<()> {
    let listener = UnixListener::bind(path).unwrap();
    thread::spawn(move || {
        for reply in replies {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let compact: Value = serde_json::from_str(reply).unwrap();
            writeln!(reader.into_inner(), "{compact}").unwrap();
        }
    })
}

/// What the bridge wrote, readable after the loop (the event thread also holds the writer).
#[derive(Clone, Default)]
struct SharedOutput(Arc<Mutex<Vec<u8>>>);

impl SharedOutput {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for SharedOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn run(input: &str, socket: &Path) -> Vec<Value> {
    let compositor = NiriCompositor::new(NiriSocket::at(socket));
    let output = SharedOutput::default();
    server::serve(input.as_bytes(), output.clone(), &compositor).unwrap();
    let text = output.text();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// A niri that answers `EventStream` with `Handled`, then sends `events` and closes.
fn fake_event_niri(listener: UnixListener, events: Vec<&'static str>) -> JoinHandle<()> {
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), r#""EventStream""#);
        let mut stream = reader.into_inner();
        writeln!(stream, r#"{{"Ok":"Handled"}}"#).unwrap();
        for event in events {
            writeln!(stream, "{event}").unwrap();
        }
    })
}

#[test]
fn a_request_line_is_answered_with_the_model_under_its_id() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let niri = fake_niri(&path, vec![include_str!("fixtures/outputs.json")]);
    let replies = run(r#"{"id":5,"method":"outputs","params":{}}"#, &path);
    niri.join().unwrap();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["id"], 5);
    assert!(replies[0].get("error").is_none());
    let names: Vec<_> = replies[0]["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|output| output["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["DP-1", "HDMI-A-1", "winit"]);
}

#[test]
fn version_is_a_string() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let niri = fake_niri(&path, vec![r#"{"Ok":{"Version":"26.04"}}"#]);
    let replies = run(r#"{"id":1,"method":"version"}"#, &path);
    niri.join().unwrap();
    assert_eq!(replies[0]["result"], "26.04");
}

#[test]
fn a_dead_niri_is_an_error_reply_with_the_agent_shape() {
    let directory = tempfile::tempdir().unwrap();
    let replies = run(
        r#"{"id":2,"method":"windows"}"#,
        &directory.path().join("gone.sock"),
    );
    assert_eq!(replies[0]["id"], 2);
    let error = &replies[0]["error"];
    assert_eq!(error["id"], "internal.error");
    assert!(error["message"].as_str().unwrap().contains("niri socket"));
    assert!(replies[0].get("result").is_none());
}

#[test]
fn garbage_is_answered_and_the_loop_goes_on() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let niri = fake_niri(&path, vec![r#"{"Ok":{"Version":"26.04"}}"#]);
    let replies = run(
        "not json\n\n{\"id\":1,\"method\":\"focus\"}\n{\"id\":3,\"method\":\"version\"}\n",
        &path,
    );
    niri.join().unwrap();
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[0]["error"]["id"], "input.invalid");
    assert_eq!(replies[1]["error"]["id"], "input.invalid");
    assert_eq!(replies[2]["result"], "26.04");
}

#[test]
fn subscribe_is_answered_then_events_are_pushed_as_lines() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let niri = fake_event_niri(
        UnixListener::bind(&path).unwrap(),
        vec![
            r#"{"WindowClosed":{"id":3}}"#,
            r#"{"ConfigLoaded":{"failed":false}}"#,
        ],
    );
    let compositor = NiriCompositor::new(NiriSocket::at(&path));
    let output = SharedOutput::default();
    server::serve(
        r#"{"id":1,"method":"subscribe"}"#.as_bytes(),
        output.clone(),
        &compositor,
    )
    .unwrap();
    niri.join().unwrap();
    // A closed window that was never opened is not told; the reload is.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !output.text().contains("config_reloaded") {
        assert!(
            std::time::Instant::now() < deadline,
            "no event came: {}",
            output.text()
        );
        thread::sleep(std::time::Duration::from_millis(10));
    }
    let lines: Vec<Value> = output
        .text()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines[0], serde_json::json!({"id": 1, "result": true}));
    assert_eq!(lines[1], serde_json::json!({"event": "config_reloaded"}));
}

#[test]
fn an_action_request_is_sent_to_niri_and_answered_true() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let niri = fake_niri(
        &path,
        vec![include_str!("fixtures/windows.json"), r#"{"Ok":"Handled"}"#],
    );
    let replies = run(
        r#"{"id":8,"method":"window_action","params":{"window":10,"action":"close"}}"#,
        &path,
    );
    niri.join().unwrap();
    assert_eq!(replies[0]["id"], 8);
    assert_eq!(replies[0]["result"], true);
}

#[test]
fn a_refusal_of_niri_is_an_error_reply_with_its_words() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let niri = fake_niri(
        &path,
        vec![
            include_str!("fixtures/windows.json"),
            r#"{"Err":"no such window"}"#,
        ],
    );
    let replies = run(
        r#"{"id":9,"method":"focus","params":{"target":"window","id":10}}"#,
        &path,
    );
    niri.join().unwrap();
    assert_eq!(replies[0]["id"], 9);
    assert!(
        replies[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no such window")
    );
}

#[test]
fn always_on_top_reaches_the_bridge_as_code_6_without_a_niri_request() {
    let directory = tempfile::tempdir().unwrap();
    let replies = run(
        r#"{"id":4,"method":"window_action","params":{"window":3,"action":"always_on_top"}}"#,
        &directory.path().join("never-asked.sock"),
    );
    assert_eq!(replies[0]["error"]["id"], "module.unsupported");
    assert_eq!(replies[0]["error"]["code"], 6);
}

#[test]
fn reload_is_sent_to_niri_and_answered_true() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let niri = fake_niri(&path, vec![r#"{"Ok":"Handled"}"#]);
    let replies = run(r#"{"id":10,"method":"reload"}"#, &path);
    niri.join().unwrap();
    assert_eq!(replies[0]["id"], 10);
    assert_eq!(replies[0]["result"], true);
}

#[test]
fn validate_config_without_params_is_input_invalid() {
    let directory = tempfile::tempdir().unwrap();
    let replies = run(
        r#"{"id":11,"method":"validate_config"}"#,
        &directory.path().join("none.sock"),
    );
    assert_eq!(replies[0]["error"]["id"], "input.invalid");
}
