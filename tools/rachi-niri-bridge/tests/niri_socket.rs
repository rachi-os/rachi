//! The niri socket client against a throwaway unix listener; never the host's niri.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use niri_ipc::{Request, Response};
use rachi_agent::ExitCode;
use rachi_niri_bridge::{NiriCompositor, NiriSocket};

fn env_of(pairs: Vec<(&'static str, PathBuf)>) -> impl Fn(&str) -> Option<OsString> {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone().into_os_string())
    }
}

/// Answers each connection with the next scripted line; returns what was asked.
fn serve(path: &Path, replies: Vec<&'static str>) -> JoinHandle<Vec<String>> {
    let listener = UnixListener::bind(path).unwrap();
    thread::spawn(move || {
        let mut asked = Vec::new();
        for reply in replies {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            asked.push(line.trim().to_owned());
            let mut stream = reader.into_inner();
            let compact: serde_json::Value = serde_json::from_str(reply).unwrap();
            writeln!(stream, "{compact}").unwrap();
        }
        asked
    })
}

#[test]
fn niri_socket_variable_wins_over_discovery() {
    let directory = tempfile::tempdir().unwrap();
    let explicit = directory.path().join("explicit.sock");
    let found = directory.path().join("niri.wayland-1.1.sock");
    std::fs::File::create(&found).unwrap();
    let lookup = env_of(vec![
        ("NIRI_SOCKET", explicit.clone()),
        ("XDG_RUNTIME_DIR", directory.path().to_owned()),
    ]);
    assert_eq!(NiriSocket::discover(lookup).unwrap().path(), explicit);
}

#[test]
fn without_the_variable_the_socket_is_found_in_the_runtime_dir() {
    let directory = tempfile::tempdir().unwrap();
    for name in [
        "other.sock",
        "niri.wayland-1.9.txt",
        "niri.wayland-1.7.sock",
    ] {
        std::fs::File::create(directory.path().join(name)).unwrap();
    }
    let lookup = env_of(vec![("XDG_RUNTIME_DIR", directory.path().to_owned())]);
    assert_eq!(
        NiriSocket::discover(lookup).unwrap().path(),
        directory.path().join("niri.wayland-1.7.sock")
    );
}

#[test]
fn no_socket_anywhere_is_an_error_not_a_panic() {
    let directory = tempfile::tempdir().unwrap();
    let lookup = env_of(vec![("XDG_RUNTIME_DIR", directory.path().to_owned())]);
    assert!(NiriSocket::discover(lookup).is_err());
    assert!(NiriSocket::discover(env_of(vec![])).is_err());
}

#[test]
fn a_request_goes_out_as_json_and_the_response_comes_back() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let server = serve(&path, vec![r#"{"Ok":{"Version":"26.04"}}"#]);
    let response = NiriSocket::at(&path).request(Request::Version).unwrap();
    assert!(matches!(response, Response::Version(version) if version == "26.04"));
    assert_eq!(server.join().unwrap(), [r#""Version""#]);
}

#[test]
fn an_error_reply_of_niri_is_an_agent_error() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let server = serve(&path, vec![r#"{"Err":"no such thing"}"#]);
    let error = NiriSocket::at(&path)
        .request(Request::ReturnError)
        .unwrap_err();
    assert!(error.message().contains("no such thing"));
    assert_eq!(error.code(), ExitCode::Failure);
    server.join().unwrap();
}

#[test]
fn a_dead_socket_is_an_error() {
    let directory = tempfile::tempdir().unwrap();
    let error = NiriSocket::at(directory.path().join("gone.sock"))
        .request(Request::Version)
        .unwrap_err();
    assert_eq!(error.code(), ExitCode::Failure);
}

#[test]
fn the_compositor_reads_state_through_the_socket() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("niri.test.sock");
    let server = serve(
        &path,
        vec![
            include_str!("fixtures/workspaces.json"),
            include_str!("fixtures/windows.json"),
        ],
    );
    let compositor = NiriCompositor::new(NiriSocket::at(&path));
    // `workspaces` needs the windows of each workspace: two requests, in this order.
    let workspaces = compositor.workspaces().unwrap();
    assert_eq!(workspaces[0].windows.len(), 2);
    assert_eq!(server.join().unwrap(), [r#""Workspaces""#, r#""Windows""#]);
}
