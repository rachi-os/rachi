#[path = "../../rachi-lock-bridge/tests/common/ordinary.rs"]
mod ordinary;

use std::fs;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use ordinary::{open_to_another_process, ordinary};
use rachi_auth::frame::{read_frame, write_frame};
use rachi_auth::{MAX_FRAME_BYTES, Verifier};
use rustix::process::{Pid, Signal, kill_process};

const NEEDLE: &str = "needle-password-4711";

fn child_command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rachi-lock-auth"))
}

fn kill(pid: u32) {
    let pid = Pid::from_raw(pid as i32).expect("pid");
    kill_process(pid, Signal::KILL).expect("kill");
}

fn wait_until_started(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let cmdline = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if String::from_utf8_lossy(&cmdline).contains("rachi-lock-auth") {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("child did not start");
}

#[test]
fn child_answers_only_yes_or_no() {
    let (parent_end, child_end) = UnixStream::pair().unwrap();
    let mut child = child_command()
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(child_end)))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut stream = parent_end;
    for (password, expected) in [
        (b"correct-horse".as_slice(), 1_u8),
        (b"wrong".as_slice(), 0),
        (b"".as_slice(), 0),
        (b"correct-horse\0".as_slice(), 0),
    ] {
        write_frame(&mut stream, password).unwrap();
        let answer = read_frame(&mut stream).unwrap().unwrap();
        assert_eq!(answer.as_slice(), [expected]);
    }
    let oversized = ((MAX_FRAME_BYTES + 1) as u32).to_be_bytes();
    std::io::Write::write_all(&mut stream, &oversized).unwrap();
    let answer = read_frame(&mut stream).unwrap().unwrap();
    assert_eq!(answer.as_slice(), [0]);
    let mut rest = Vec::new();
    stream.read_to_end(&mut rest).unwrap();
    assert!(rest.is_empty());
    assert!(!child.wait().unwrap().success());

    let mut verifier = Verifier::spawn(child_command()).unwrap();
    assert!(verifier.check(b"correct-horse"));
    assert!(!verifier.check(b"wrong"));
    assert!(!verifier.check(&vec![b'a'; MAX_FRAME_BYTES + 1]));
}

#[test]
fn child_killed_mid_check_counts_as_failure() {
    let mut verifier = Verifier::spawn(child_command()).unwrap();
    let pid = verifier.child_id();
    let asking = thread::spawn(move || verifier.check(b"hang-forever"));
    wait_until_started(pid);
    thread::sleep(Duration::from_millis(200));
    kill(pid);
    assert!(!asking.join().unwrap());
}

fn socket_inodes(pid: u32) -> Vec<String> {
    fs::read_dir(format!("/proc/{pid}/fd"))
        .unwrap()
        .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
        .filter_map(|target| {
            let text = target.to_string_lossy().into_owned();
            text.strip_prefix("socket:[")?
                .strip_suffix(']')
                .map(str::to_owned)
        })
        .collect()
}

#[test]
fn no_named_socket_is_created() {
    let mut verifier = Verifier::spawn(child_command()).unwrap();
    let child = verifier.child_id();
    wait_until_started(child);
    assert!(verifier.check(b"correct-horse"));

    // The child lets nobody but root read its table of open files (the last test of this file),
    // so the pair is looked at from the parent's end; the VM scenario
    // `session_lock_password_isolation` reads the child's own table as root.
    let inodes = socket_inodes(std::process::id());
    assert!(
        !inodes.is_empty(),
        "the parent's end of the pair must be visible in its fd table"
    );
    let table = fs::read_to_string("/proc/net/unix").unwrap();
    for line in table.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 8 && inodes.iter().any(|inode| inode == fields[6]) {
            panic!("a socket of the test tree has a path: {line}");
        }
    }
    let seen = table
        .lines()
        .skip(1)
        .filter(|line| {
            inodes
                .iter()
                .any(|inode| line.split_whitespace().nth(6) == Some(inode))
        })
        .count();
    assert!(
        seen >= 1,
        "the parent's end of the pair is listed without a path"
    );
}

#[test]
fn password_not_in_child_argv_or_env() {
    let mut verifier = Verifier::spawn(child_command()).unwrap();
    let pid = verifier.child_id();
    let asking = thread::spawn(move || verifier.check(format!("hang-{NEEDLE}").as_bytes()));
    wait_until_started(pid);
    thread::sleep(Duration::from_millis(200));
    let arguments = fs::read(format!("/proc/{pid}/cmdline")).unwrap();
    assert!(
        !String::from_utf8_lossy(&arguments).contains(NEEDLE),
        "password found in the arguments"
    );
    // The environment of the child is closed to the user's other processes; where it can be read
    // (as root), the password is not in it.
    match fs::read(format!("/proc/{pid}/environ")) {
        Ok(environment) => assert!(
            !String::from_utf8_lossy(&environment).contains(NEEDLE),
            "password found in the environment"
        ),
        Err(cause) => assert_eq!(cause.kind(), std::io::ErrorKind::PermissionDenied),
    }
    kill(pid);
    assert!(!asking.join().unwrap());
}

/// Another process of the same user reaches a running program through `/proc/<pid>`: its open
/// files (the socketpair cannot be opened again that way, a pipe can), its memory with the
/// password in it. The child closes that door before it reads anything.
#[test]
fn the_child_shows_another_process_of_the_user_neither_its_files_nor_its_memory() {
    let verifier = Verifier::spawn(ordinary(child_command())).unwrap();
    let pid = verifier.child_id();
    wait_until_started(pid);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        // `fd/0` is a socket, which nobody can open again: the directory is asked instead.
        let open = open_to_another_process(pid, &["mem"]);
        let listed = lists_files(pid);
        if open.is_empty() && !listed {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "open to the user's other processes: {open:?}, its files are listed: {listed}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Whether another process of the user can list the open files of the process.
fn lists_files(process: u32) -> bool {
    let mut reader = Command::new("ls");
    reader.arg(format!("/proc/{process}/fd"));
    ordinary(reader)
        .output()
        .expect("the reader runs")
        .status
        .success()
}
