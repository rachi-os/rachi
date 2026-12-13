//! The daemon starts `rachi-layoutd`, brings it back when it dies and stops it
//! with itself. The layout daemon is another crate, reached only as a program:
//! it is looked up beside this tool's own binary and built once when absent.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rachi_ipc::client::Client;

const TOOL: &str = env!("CARGO_BIN_EXE_rachi-wmd");
const SOON: Duration = Duration::from_secs(15);

fn layoutd_program() -> PathBuf {
    let path = PathBuf::from(TOOL).with_file_name("rachi-layoutd");
    if !path.exists() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let built = Command::new(cargo)
            .args([
                "build",
                "-q",
                "-p",
                "rachi-layoutd",
                "--bin",
                "rachi-layoutd",
            ])
            .status()
            .unwrap();
        assert!(built.success(), "building rachi-layoutd");
    }
    path
}

fn children_of(parent: u32) -> Vec<u32> {
    let tasks = fs::read_dir(format!("/proc/{parent}/task")).unwrap();
    tasks
        .filter_map(|task| fs::read_to_string(task.ok()?.path().join("children")).ok())
        .flat_map(|text| {
            text.split_whitespace()
                .filter_map(|pid| pid.parse().ok())
                .collect::<Vec<u32>>()
        })
        .collect()
}

fn waits_for<Found>(what: &str, mut probe: impl FnMut() -> Option<Found>) -> Found {
    let deadline = Instant::now() + SOON;
    while Instant::now() < deadline {
        if let Some(found) = probe() {
            return found;
        }
        sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for {what}");
}

struct Running {
    wmd: Child,
    layout_socket: PathBuf,
    _directory: tempfile::TempDir,
}

impl Running {
    fn start() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let runtime = directory.path().join("run");
        fs::create_dir_all(&runtime).unwrap();
        let wmd = Command::new(TOOL)
            .args(["--dev-compositor", "mem", "--socket"])
            .arg(directory.path().join("wm.sock"))
            .env("RACHI_LAYOUTD", layoutd_program())
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("HOME", directory.path())
            .env("XDG_STATE_HOME", directory.path().join("state"))
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        Self {
            wmd,
            layout_socket: runtime.join("rachi/layout.sock"),
            _directory: directory,
        }
    }

    fn layoutd(&self) -> Option<u32> {
        children_of(self.wmd.id()).first().copied()
    }

    fn answers(&self) -> bool {
        Client::connect(&self.layout_socket)
            .and_then(|mut client| client.request("layout.list", serde_json::json!({})))
            .is_ok()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.wmd.try_wait(), Ok(None)) {
            signal("TERM", self.wmd.id());
        }
        let _ = self.wmd.wait();
    }
}

fn signal(name: &str, pid: u32) {
    let status = Command::new("kill")
        .arg(format!("-{name}"))
        .arg(pid.to_string())
        .status()
        .unwrap();
    assert!(status.success(), "kill -{name} {pid}");
}

fn alive(pid: u32) -> bool {
    fs::metadata(format!("/proc/{pid}")).is_ok()
}

#[test]
fn wmd_starts_layoutd_and_brings_a_killed_one_back() {
    let running = Running::start();
    let first = waits_for("layoutd to start", || running.layoutd());
    waits_for("layoutd to answer", || running.answers().then_some(()));

    signal("KILL", first);
    let second = waits_for("a new layoutd", || {
        running.layoutd().filter(|pid| *pid != first)
    });
    waits_for("the new layoutd to answer", || {
        running.answers().then_some(())
    });
    assert_ne!(first, second);
}

#[test]
fn wmd_stops_layoutd_when_it_stops() {
    let mut running = Running::start();
    let layoutd = waits_for("layoutd to start", || running.layoutd());
    waits_for("layoutd to answer", || running.answers().then_some(()));

    signal("TERM", running.wmd.id());
    let status = running.wmd.wait().unwrap();
    assert!(status.success(), "wmd stops cleanly: {status}");
    waits_for("layoutd to be gone", || (!alive(layoutd)).then_some(()));
}
