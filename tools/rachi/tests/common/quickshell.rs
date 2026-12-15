//! Quickshell offscreen with a config of `apps/rachi-shell/tests`, for the tests that need the real host. It
//! prints one `PROBE` line per report; the tests read them. Without Quickshell the tests skip, and `REQUIRE_QT=1`
//! (the `qml` job of CI) turns the skip into a failure.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

const SOON: Duration = Duration::from_secs(30);

/// Quickshell with a probe config; killed when dropped, also on a panic.
pub struct Probe {
    child: Child,
    lines: Receiver<String>,
}

impl Probe {
    /// `env` is set on Quickshell, the `XDG_RUNTIME_DIR` of the session included.
    pub fn start(
        config: &str,
        runtime: &Path,
        env: &[(String, Option<String>)],
        extra: &[(&str, String)],
    ) -> Self {
        let root = repository_root();
        let mut command = Command::new("sh");
        command
            .args(["-c", "exec quickshell --no-color -p \"$1\" 2>&1", "sh"])
            .arg(root.join("apps/rachi-shell/tests").join(config))
            .env_remove("WAYLAND_DISPLAY")
            .env("QT_QPA_PLATFORM", "offscreen")
            .env("QML_IMPORT_PATH", root.join("apps/rachi-shell"))
            .env("QS_DISABLE_CRASH_HANDLER", "1");
        for (name, value) in env {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        command.env("XDG_RUNTIME_DIR", runtime);
        for (name, value) in extra {
            command.env(name, value);
        }
        let mut child = command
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

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn alive(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    /// The exit code once Quickshell ends by itself; `None` when it is still running after the wait.
    pub fn exit_code(&mut self) -> Option<i32> {
        let deadline = std::time::Instant::now() + SOON;
        while std::time::Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            thread::sleep(Duration::from_millis(50));
        }
        None
    }

    /// The next line that starts with `prefix`; the lines before it are dropped.
    pub fn next_matching(&self, prefix: &str) -> String {
        loop {
            let line = self
                .lines
                .recv_timeout(SOON)
                .unwrap_or_else(|_| panic!("no PROBE line `{prefix}` in time"));
            if line.starts_with(prefix) {
                return line;
            }
        }
    }

    /// Every line that arrives within `window`.
    pub fn drain(&self, window: Duration) -> Vec<String> {
        let mut found = Vec::new();
        while let Ok(line) = self.lines.recv_timeout(window) {
            found.push(line);
        }
        found
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

pub fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// A session runtime directory the way systemd makes it: owned by the user, mode 0700.
pub fn runtime_dir(parent: &Path) -> PathBuf {
    let runtime = parent.join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    runtime
}

pub fn quickshell_missing() -> bool {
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
        eprintln!("shell_plugins: SKIPPED, quickshell not found");
    }
    !present
}
