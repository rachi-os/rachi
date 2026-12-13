//! `rachi-fake-niri` as a process: the contract tool reaches the fake only this way.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Running {
    fn start(socket: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rachi-fake-niri"))
            .arg(socket)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
        }
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        line.trim().to_owned()
    }

    fn command(&mut self, command: &str) -> String {
        writeln!(self.stdin.as_mut().unwrap(), "{command}").unwrap();
        self.line()
    }
}

#[test]
fn it_prints_its_socket_when_ready_and_answers_niri_requests() {
    let directory = tempfile::tempdir().unwrap();
    let socket = directory.path().join("niri.test.sock");
    let mut fake = Running::start(&socket);
    assert_eq!(fake.line(), socket.display().to_string());
    let mut stream = UnixStream::connect(&socket).unwrap();
    writeln!(stream, "\"Version\"").unwrap();
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).unwrap();
    assert!(reply.contains("Version"), "{reply}");
    drop(fake.stdin.take());
    assert!(fake.child.wait().unwrap().success());
}

#[test]
fn spawn_and_close_lines_make_and_remove_windows() {
    let directory = tempfile::tempdir().unwrap();
    let mut fake = Running::start(&directory.path().join("niri.test.sock"));
    fake.line();
    let first: u64 = fake.command("spawn org.example.one").parse().unwrap();
    let second: u64 = fake.command("spawn org.example.two").parse().unwrap();
    assert_ne!(first, second);
    assert_eq!(fake.command(&format!("close {first}")), "ok");
    assert!(fake.command("close nonsense").starts_with("error"));
    assert!(fake.command("dance").starts_with("error"));
}
