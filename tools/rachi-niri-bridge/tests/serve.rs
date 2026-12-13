//! The loop of the bridge on in-memory lines and a throwaway niri socket; never the host's niri.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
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

fn run(input: &str, socket: &Path) -> Vec<Value> {
    let compositor = NiriCompositor::new(NiriSocket::at(socket));
    let mut output = Vec::new();
    server::serve(input.as_bytes(), &mut output, &compositor).unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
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
