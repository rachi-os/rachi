//! The bridge reads passwords from a pipe. A pipe, unlike a socketpair, can be opened again through
//! `/proc/<pid>/fd` by any process that may look at the owner of the descriptor, so the bridge makes
//! itself a process the user's other processes may not look at.

#[path = "common/ordinary.rs"]
mod ordinary;

use std::os::unix::fs::{chown, fchown};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use ordinary::{open_to_another_process, ordinary, other_than_root};

const FILES: [&str; 3] = ["fd/0", "fd/1", "mem"];

/// Starts the command as an ordinary user, with pipes of that user: a pipe belongs to whoever made
/// it, and one made by root is closed to others without the process doing anything.
fn start(mut command: Command) -> Child {
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let process = ordinary(command).spawn().unwrap();
    if let Some(user) = other_than_root() {
        fchown(process.stdin.as_ref().unwrap(), Some(user), Some(user)).unwrap();
        fchown(process.stdout.as_ref().unwrap(), Some(user), Some(user)).unwrap();
    }
    process
}

#[test]
fn another_process_of_the_user_cannot_write_into_the_pipe_of_the_bridge_through_proc() {
    let runtime = tempfile::tempdir().unwrap();
    if let Some(user) = other_than_root() {
        chown(runtime.path(), Some(user), Some(user)).unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_rachi-lock-bridge"));
    command
        .env_clear()
        .env("HOME", runtime.path())
        .env("XDG_RUNTIME_DIR", runtime.path())
        .stderr(Stdio::null());
    let mut bridge = start(command);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut open = open_to_another_process(bridge.id(), &FILES);
    while !open.is_empty() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
        open = open_to_another_process(bridge.id(), &FILES);
    }
    // A bridge that ended is closed too, and says nothing about one that runs.
    let ended = bridge.try_wait().unwrap();
    let _ = bridge.kill();
    let _ = bridge.wait();
    assert!(ended.is_none(), "the bridge ended by itself: {ended:?}");
    assert!(
        open.is_empty(),
        "open to the user's other processes: {open:?}"
    );
}

/// The check above sees an open door: the pipes of a process that did not close itself are open.
#[test]
fn the_pipes_of_an_ordinary_process_are_open() {
    let mut process = start(Command::new("cat"));
    let open = open_to_another_process(process.id(), &["fd/0"]);
    let _ = process.kill();
    let _ = process.wait();
    assert_eq!(open.len(), 2, "{open:?}");
}
