//! The daemon as a process on a system root in a temporary directory: it
//! refuses a module of another contract, and it goes on when niri restarts.
//! The fake niri and the bridge are other crates (the bridge is GPL), reached
//! only as programs: they are looked up beside this tool's own binary and
//! built once with cargo when they are not there.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::time::{Duration, Instant};

use rachi_agent::ExitCode;
use rachi_ipc::client::Client;
use rachi_paths::SystemPaths;
use rachi_wm::{CONTRACT_VERSION, WmEvent};
use rachi_wmd::topics;
use tempfile::TempDir;

const TOOL: &str = env!("CARGO_BIN_EXE_rachi-wmd");
const SOON: Duration = Duration::from_secs(10);

fn built(program: &str, package: &str, features: &[&str]) -> PathBuf {
    let path = PathBuf::from(TOOL).with_file_name(program);
    if !path.exists() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut build = Command::new(cargo);
        build.args(["build", "-q", "-p", package, "--bin", program]);
        if !features.is_empty() {
            build.args(["--features", &features.join(",")]);
        }
        assert!(build.status().unwrap().success(), "building {program}");
    }
    path
}

/// A system root where `wm.niri` is enabled and its manifest speaks `contract`.
fn system_with_niri(contract: u32) -> (TempDir, SystemPaths) {
    let directory = tempfile::tempdir().unwrap();
    let paths = SystemPaths::new(directory.path().join("root"));
    let put = |path: PathBuf, text: String| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    put(
        paths.modules_config(),
        "schema = 1\nenabled = [\"wm.niri\"]\n".to_owned(),
    );
    put(
        paths.modules_dir().join("wm/niri.toml"),
        format!("id = \"niri\"\nkind = \"wm\"\ncontract = {contract}\ncaps = []\n"),
    );
    (directory, paths)
}

fn wmd(paths: &SystemPaths, socket: &Path) -> Command {
    let mut command = Command::new(TOOL);
    command
        .args(["--json", "--no-layoutd", "--root"])
        .arg(paths.root())
        .arg("--socket")
        .arg(socket);
    command
}

#[test]
fn wmd_refuses_unknown_contract() {
    let (directory, paths) = system_with_niri(CONTRACT_VERSION + 1);
    let socket = directory.path().join("wm.sock");
    let output: Output = wmd(&paths, &socket).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(i32::from(ExitCode::Unsupported.as_u8()))
    );
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("module.unsupported"), "{text}");
    assert!(text.contains("wm.niri"), "{text}");
    assert!(!socket.exists(), "no socket was made");
}

struct FakeNiri {
    process: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl FakeNiri {
    /// A stale socket file of an earlier run is removed first, as niri does.
    fn start(socket: &Path) -> Self {
        let _ = fs::remove_file(socket);
        let program = built("rachi-fake-niri", "rachi-niri-bridge", &["testing"]);
        let mut process = Command::new(program)
            .arg(socket)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = process.stdin.take();
        let mut stdout = BufReader::new(process.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        assert!(!line.trim().is_empty(), "the fake printed its socket");
        Self {
            process,
            stdin,
            stdout,
        }
    }

    fn spawn_window(&mut self, app_id: &str) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "spawn {app_id}").unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        line.trim().parse::<u64>().expect("the id of the window");
    }

    /// Stops the process: closing its input is how it ends cleanly.
    fn stop(mut self) {
        self.stdin.take();
        self.process.wait().unwrap();
    }
}

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn connect(socket: &Path) -> Client {
    let started = Instant::now();
    loop {
        match Client::connect(socket) {
            Ok(client) => return client,
            Err(error) => assert!(started.elapsed() < SOON, "the daemon is not there: {error}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn opened_app(client: &mut Client, app_id: &str) -> bool {
    let deadline = Instant::now() + SOON;
    while Instant::now() < deadline {
        let Ok(Some(message)) = client.next_event(Some(Duration::from_millis(500))) else {
            continue;
        };
        let event: Result<WmEvent, _> = serde_json::from_value(message.data);
        if matches!(event, Ok(WmEvent::WindowOpened { window }) if window.app_id.as_deref() == Some(app_id))
        {
            return true;
        }
    }
    false
}

#[test]
fn wmd_survives_niri_restart() {
    let bridge = built("rachi-niri-bridge", "rachi-niri-bridge", &[]);
    let (directory, paths) = system_with_niri(CONTRACT_VERSION);
    let niri_socket = directory.path().join("niri.fake.sock");
    let wm_socket = directory.path().join("wm.sock");
    let mut niri = FakeNiri::start(&niri_socket);
    let _daemon = Daemon(
        wmd(&paths, &wm_socket)
            .env("RACHI_NIRI_BRIDGE", bridge)
            .env("NIRI_SOCKET", &niri_socket)
            .spawn()
            .unwrap(),
    );

    let mut client = connect(&wm_socket);
    client.subscribe(&[topics::EVENT]).unwrap();
    niri.spawn_window("before");
    assert!(opened_app(&mut client, "before"), "events flow at first");

    niri.stop();
    assert!(
        client
            .request(topics::WINDOWS, serde_json::json!({}))
            .is_err(),
        "a read while niri is away is an error, not a hang"
    );
    let mut niri = FakeNiri::start(&niri_socket);
    // The new niri counts from 1 again: the bridge tells a reused id as a change, a new id as an opening.
    niri.spawn_window("after");
    niri.spawn_window("after-second");
    assert!(opened_app(&mut client, "after-second"), "events resume");
    let windows = client
        .request(topics::WINDOWS, serde_json::json!({}))
        .unwrap();
    assert!(windows.to_string().contains("after"), "{windows}");
}

fn exit_of(daemon: &mut Daemon) -> Option<i32> {
    let deadline = Instant::now() + SOON;
    while Instant::now() < deadline {
        if let Some(status) = daemon.0.try_wait().unwrap() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

#[test]
fn wmd_exits_cleanly_on_sigterm_and_when_niri_is_gone_for_good() {
    let bridge = built("rachi-niri-bridge", "rachi-niri-bridge", &[]);
    let (directory, paths) = system_with_niri(CONTRACT_VERSION);
    let niri_socket = directory.path().join("niri.fake.sock");
    let start = |name: &str| {
        let socket = directory.path().join(name);
        let daemon = Daemon(
            wmd(&paths, &socket)
                .args(["--gone-after", "1"])
                .env("RACHI_NIRI_BRIDGE", &bridge)
                .env("NIRI_SOCKET", &niri_socket)
                .spawn()
                .unwrap(),
        );
        drop(connect(&socket));
        daemon
    };

    let niri = FakeNiri::start(&niri_socket);
    let mut terminated = start("term.sock");
    let kill = Command::new("kill")
        .args(["-TERM", &terminated.0.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    assert_eq!(exit_of(&mut terminated), Some(0), "SIGTERM ends it cleanly");

    let mut abandoned = start("gone.sock");
    niri.stop();
    assert_eq!(
        exit_of(&mut abandoned),
        Some(0),
        "a niri that is gone for good ends the daemon cleanly"
    );
}
