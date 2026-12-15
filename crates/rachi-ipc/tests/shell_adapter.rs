//! The QML adapter of the shell (`apps/rachi-shell`, `Rachi.Shell.Ipc`) against a real `rachi-ipc` server in a
//! temporary directory. Quickshell runs offscreen with `apps/rachi-shell/tests/probe.qml`, which opens no
//! window and prints one `PROBE` line per report of the adapter. Without Quickshell the tests skip, and
//! `REQUIRE_QT=1` (the `qml` job of CI) turns the skip into a failure.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rachi_ipc::server::{Options, Publisher, Reply, Request, Server, Service, Stopper};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde_json::{Value, json};

const SOON: Duration = Duration::from_secs(20);

struct Level(u64);

impl Service for Level {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: "probe".to_owned(),
            version: "0.0.0".to_owned(),
            topics: vec!["probe.level".to_owned()],
        }
    }

    fn request(&self, _request: Request, reply: Reply) {
        reply.send(Ok(Value::Null));
    }

    fn state(&self, topic: &str) -> Option<Value> {
        (topic == "probe.level").then(|| json!(self.0))
    }
}

struct Daemon {
    publisher: Publisher,
    stopper: Stopper,
    thread: Option<JoinHandle<()>>,
}

impl Daemon {
    fn start(socket: &Path, level: u64) -> Self {
        let server = Server::bind(socket, Arc::new(Level(level)), Options::default()).unwrap();
        Self {
            publisher: server.publisher(),
            stopper: server.stopper(),
            thread: Some(thread::spawn(move || server.run())),
        }
    }

    fn stop(&mut self) {
        self.stopper.stop();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Quickshell with the probe; killed when the test ends, also on a panic.
struct Probe {
    child: Child,
    lines: Receiver<String>,
}

impl Probe {
    fn start(socket: &Path, runtime: &Path, root: &Path) -> Self {
        let mut child = Command::new("sh")
            .args(["-c", "exec quickshell --no-color -p \"$1\" 2>&1", "sh"])
            .arg(root.join("apps/rachi-shell/tests/probe.qml"))
            .env_remove("WAYLAND_DISPLAY")
            .env("QT_QPA_PLATFORM", "offscreen")
            .env("QML_IMPORT_PATH", root.join("apps/rachi-shell"))
            .env("XDG_RUNTIME_DIR", runtime)
            .env("QS_DISABLE_CRASH_HANDLER", "1")
            .env("RACHI_SHELL_SOCKET", socket)
            .stdout(Stdio::piped())
            .spawn()
            .expect("quickshell starts");
        let output = child.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                eprintln!("quickshell: {line}");
                if let Some(report) = line.split("PROBE ").nth(1) {
                    sender.send(report.trim().to_owned()).ok();
                }
            }
        });
        Self { child, lines }
    }

    fn next(&self) -> String {
        self.lines
            .recv_timeout(SOON)
            .expect("the adapter reported in time")
    }

    fn next_matching(&self, prefix: &str) -> String {
        loop {
            let line = self.next();
            if line.starts_with(prefix) {
                return line;
            }
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn quickshell_missing() -> bool {
    let present = Command::new("quickshell")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !present {
        assert_ne!(
            std::env::var("REQUIRE_QT").as_deref(),
            Ok("1"),
            "REQUIRE_QT=1, a missing Quickshell is a failure"
        );
        eprintln!("shell_adapter: SKIPPED, quickshell not found");
    }
    !present
}

struct Scene {
    socket: PathBuf,
    runtime: PathBuf,
    _directory: tempfile::TempDir,
}

fn scene() -> Scene {
    let directory = tempfile::tempdir().unwrap();
    let runtime = directory.path().join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    Scene {
        socket: directory.path().join("rachi").join("probe.sock"),
        runtime,
        _directory: directory,
    }
}

#[test]
fn adapter_gets_state_then_events() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let daemon = Daemon::start(&scene.socket, 7);
    let probe = Probe::start(&scene.socket, &scene.runtime, &repository_root());

    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":7}"#);
    daemon.publisher.publish("probe.level", json!(8)).unwrap();
    assert_eq!(probe.next_matching("event"), "event probe.level 8");
}

#[test]
fn adapter_reconnects_after_daemon_restart() {
    if quickshell_missing() {
        return;
    }
    let scene = scene();
    let mut daemon = Daemon::start(&scene.socket, 1);
    let probe = Probe::start(&scene.socket, &scene.runtime, &repository_root());
    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":1}"#);

    daemon.stop();
    assert_eq!(probe.next_matching("ready"), "ready false");
    thread::sleep(Duration::from_millis(600));
    let _restarted = Daemon::start(&scene.socket, 2);

    assert_eq!(probe.next_matching("state"), r#"state {"probe.level":2}"#);
}
