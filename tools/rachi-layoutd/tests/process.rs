//! The program itself, on the compositor in memory: it makes its socket,
//! answers `layout.list` and keeps the positions file where it is told.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rachi_ipc::client::Client;
use rachi_layoutd::topics::{self, WorkspaceMode};
use serde_json::json;

#[test]
fn the_program_serves_layout_list_on_mem() {
    let directory = tempfile::tempdir().unwrap();
    let socket = directory.path().join("layout.sock");
    let mut child = Command::new(env!("CARGO_BIN_EXE_rachi-layoutd"))
        .args(["--dev-compositor", "mem", "--socket"])
        .arg(&socket)
        .arg("--positions")
        .arg(directory.path().join("positions.json"))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    let mut client = loop {
        match Client::connect(&socket) {
            Ok(client) => break client,
            Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            Err(cause) => panic!("no socket: {cause}"),
        }
    };
    let listed: Vec<WorkspaceMode> =
        serde_json::from_value(client.request(topics::LIST, json!({})).unwrap()).unwrap();
    assert_eq!(listed.len(), 2);
    child.kill().unwrap();
    child.wait().unwrap();
}
