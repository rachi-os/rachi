//! The bridge reads passwords from a pipe. A pipe, unlike a socketpair, can be opened again through
//! `/proc/<pid>/fd` by any process that may look at the owner of the descriptor, so the bridge makes
//! itself a process the user's other processes may not look at.

use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn another_process_of_the_user_cannot_write_into_the_pipe_of_the_bridge_through_proc() {
    let runtime = tempfile::tempdir().unwrap();
    let mut bridge = Command::new(env!("CARGO_BIN_EXE_rachi-lock-bridge"))
        .env_clear()
        .env("XDG_RUNTIME_DIR", runtime.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = bridge.id();
    let refused = |opened: std::io::Result<fs::File>| {
        opened.is_err_and(|cause| cause.kind() == ErrorKind::PermissionDenied)
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut closed = false;
    while !closed && Instant::now() < deadline {
        closed = refused(
            OpenOptions::new()
                .write(true)
                .open(format!("/proc/{pid}/fd/0")),
        ) && refused(fs::File::open(format!("/proc/{pid}/fd/1")))
            && refused(fs::File::open(format!("/proc/{pid}/mem")));
        thread::sleep(Duration::from_millis(20));
    }
    let _ = bridge.kill();
    let _ = bridge.wait();
    assert!(
        closed,
        "the pipes and the memory of the bridge are open to the user's other processes"
    );
}
