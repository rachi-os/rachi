//! `same_component_same_result_on_shell_adapter_and_fixture` (05.2, experiment 8 part 3): the same
//! `Probe.qml` shows the same values when Quickshell fills the `Rachi.Ui` singletons through the fallback
//! adapter (`qml/experiments/shell/ShellHost.qml` + `rachi-core-serve` on a Unix socket) as under the
//! fixture host. Quickshell runs offscreen: no compositor is in the image, and the config opens no window.

mod common;

use common::{collect_snapshots, fixture_snapshots, repository_root};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Kills the child when the test ends, also on a panic, so no server outlives a failed run.
struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn wait_for_socket(socket: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !socket.exists() {
        assert!(Instant::now() < deadline, "rachi-core-serve did not listen");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn shell_snapshots(root: &Path) -> Vec<String> {
    let fixtures = root.join("qml/experiments/fixtures");
    let dir = std::env::temp_dir().join(format!("rachi-shell-{}", std::process::id()));
    let runtime = dir.join("runtime");
    std::fs::create_dir_all(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let theme_file = dir.join("Theme.json");
    std::fs::copy(fixtures.join("Theme.json"), &theme_file).unwrap();
    let socket = dir.join("core.sock");

    let _server = Command::new(env!("CARGO_BIN_EXE_rachi-core-serve"))
        .arg(&socket)
        .arg(&theme_file)
        .stdout(Stdio::null())
        .spawn()
        .map(KillOnDrop)
        .expect("rachi-core-serve starts");
    wait_for_socket(&socket);

    let mut command = Command::new("sh");
    common::isolation::isolate(&mut command, &dir.join("home"));
    let mut shell = command
        .args(["-c", "exec quickshell --no-color -p \"$1\" 2>&1", "sh"])
        .arg(root.join("qml/experiments/shell/shell.qml"))
        .env("QML_IMPORT_PATH", root.join("qml"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("RACHI_CORE_SOCKET", &socket)
        .stdout(Stdio::piped())
        .spawn()
        .map(KillOnDrop)
        .expect("quickshell starts (dev container)");
    let output = shell.0.stdout.take().unwrap();
    let snapshots = collect_snapshots(&mut shell.0, output, &theme_file, &fixtures);
    std::fs::remove_dir_all(&dir).ok();
    snapshots
}

#[test]
fn same_component_same_result_on_shell_adapter_and_fixture() {
    let root = repository_root();
    let fixture = fixture_snapshots(&root);
    let shell = shell_snapshots(&root);
    assert_eq!(fixture.len(), 3, "fixture snapshots: {fixture:?}");
    assert_eq!(shell, fixture);
}
