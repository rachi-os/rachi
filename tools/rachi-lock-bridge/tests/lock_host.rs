//! The host adapter of the lock (`apps/rachi-lock/LockHost.qml`) against a bridge that dies.
//! Quickshell runs offscreen with `apps/rachi-lock/tests/probe.qml` and a copy of the adapter in a
//! temporary directory; `rachi-lock-bridge` on its `PATH` is a script that writes down what it was
//! started as and what it read, and answers every attempt with `denied`. No lock is taken and no
//! compositor is asked. Without Quickshell the test skips, and `REQUIRE_QT=1` (the `qml` job of CI)
//! turns the skip into a failure.

use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const SOON: Duration = Duration::from_secs(20);

/// Writes `start <pid>` and then every line it reads to `$BRIDGE_LOG`; `check` is answered with
/// `denied`.
const FAKE_BRIDGE: &str = r#"#!/bin/sh
echo "start $$" >> "$BRIDGE_LOG"
while IFS= read -r line; do
    echo "$$ $line" >> "$BRIDGE_LOG"
    case "$line" in check\ *) echo denied ;; esac
done
"#;

/// Grants the first attempt and dies at once, before it could read `unlocked`: the bridge that is
/// killed between the two. Every later one writes down what it reads, and ends as the real bridge
/// does once it read `unlocked`.
const FAKE_BRIDGE_DYING_AFTER_GRANTED: &str = r#"#!/bin/sh
echo "start $$" >> "$BRIDGE_LOG"
while IFS= read -r line; do
    echo "$$ $line" >> "$BRIDGE_LOG"
    case "$line" in
        check\ *)
            if [ ! -e "$BRIDGE_LOG.granted" ]; then
                : > "$BRIDGE_LOG.granted"
                echo granted
                kill -KILL $$
            fi
            echo denied ;;
        unlocked) exit 0 ;;
    esac
done
"#;

/// Quickshell with the probe; killed when the test ends, also on a panic.
struct Probe {
    child: Child,
    reports: Receiver<String>,
}

impl Probe {
    fn start(directory: &Path, log: &Path) -> Self {
        Self::start_with(directory, log, "probe.qml")
    }

    fn start_with(directory: &Path, log: &Path, probe: &str) -> Self {
        let path = format!(
            "{}:{}",
            directory.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut child = Command::new("sh")
            .args(["-c", "exec quickshell --no-color -p \"$1\" 2>&1", "sh"])
            .arg(directory.join(probe))
            .env_remove("WAYLAND_DISPLAY")
            .env("QT_QPA_PLATFORM", "offscreen")
            .env("XDG_RUNTIME_DIR", directory.join("runtime"))
            .env("QS_DISABLE_CRASH_HANDLER", "1")
            .env("PATH", path)
            .env("BRIDGE_LOG", log)
            .stdout(Stdio::piped())
            .spawn()
            .expect("quickshell starts");
        let output = child.stdout.take().unwrap();
        let (sender, reports) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                eprintln!("quickshell: {line}");
                if let Some(report) = line.split("PROBE ").nth(1) {
                    sender.send(report.trim().to_owned()).ok();
                }
            }
        });
        Self { child, reports }
    }

    /// Every report up to now.
    fn reports(&self) -> Vec<String> {
        self.reports.try_iter().collect()
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn repository_file(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn quickshell_missing() -> bool {
    let present = Command::new("quickshell")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !present {
        assert!(
            std::env::var("REQUIRE_QT").as_deref() != Ok("1"),
            "REQUIRE_QT=1 and there is no quickshell"
        );
        eprintln!("SKIPPED: there is no quickshell, nothing was tested");
    }
    !present
}

/// The bridges started so far, by process id, in order.
fn started(log: &Path) -> Vec<i32> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.strip_prefix("start ")?.parse().ok())
        .collect()
}

/// What the bridge `process` read so far.
fn read_by(log: &Path, process: i32) -> Vec<String> {
    let own = format!("{process} ");
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.strip_prefix(&own).map(str::to_owned))
        .collect()
}

fn wait_until(what: &str, mut reached: impl FnMut() -> bool) {
    let started = Instant::now();
    while !reached() {
        assert!(started.elapsed() < SOON, "not within {SOON:?}: {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn kill(process: i32) {
    let killed = Command::new("kill")
        .args(["-KILL", &process.to_string()])
        .status()
        .expect("kill runs");
    assert!(killed.success(), "the bridge {process} was not killed");
}

#[test]
fn a_bridge_that_died_is_started_again_and_told_the_lock_and_nothing_unlocks() {
    if quickshell_missing() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let directory = root.path();
    fs::create_dir_all(directory.join("bin")).unwrap();
    fs::create_dir_all(directory.join("runtime")).unwrap();
    for (from, to) in [
        ("apps/rachi-lock/LockHost.qml", "LockHost.qml"),
        ("apps/rachi-lock/tests/probe.qml", "probe.qml"),
    ] {
        fs::copy(repository_file(from), directory.join(to)).unwrap();
    }
    let fake = directory.join("bin/rachi-lock-bridge");
    fs::write(&fake, FAKE_BRIDGE).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let log = directory.join("bridge.log");

    let probe = Probe::start(directory, &log);
    wait_until(
        "the first bridge is told the lock and gets an attempt",
        || {
            started(&log).first().is_some_and(|first| {
                let read = read_by(&log, *first);
                read.first().is_some_and(|line| line == "locked")
                    && read.iter().any(|line| line == "check attempt")
            })
        },
    );
    let first = started(&log)[0];

    for round in 1..=2 {
        kill(*started(&log).last().unwrap());
        wait_until("a new bridge is told the lock and gets an attempt", || {
            let bridges = started(&log);
            bridges.len() == round + 1 && {
                let read = read_by(&log, bridges[round]);
                read.first().is_some_and(|line| line == "locked")
                    && read.iter().any(|line| line == "check attempt")
            }
        });
    }
    assert!(!started(&log)[1..].contains(&first));

    let reports = probe.reports();
    assert!(
        reports.iter().any(|report| report == "denied"),
        "no answer reached the QML: {reports:?}"
    );
    assert!(
        !reports.iter().any(|report| report == "granted"),
        "the QML was told to unlock: {reports:?}"
    );
    let log_text = fs::read_to_string(&log).unwrap();
    assert!(
        !log_text.contains("unlocked"),
        "a bridge was told the session is unlocked:\n{log_text}"
    );
}

/// Review of the lock, narrow case: the bridge dies after `granted` and before it read `unlocked`,
/// so nobody stopped the unit and the lock process stayed with an open session. The adapter starts
/// a bridge again and tells it `unlocked`: that one stops the unit, as the dead one would have.
#[test]
fn a_bridge_that_died_after_granted_is_replaced_by_one_that_is_told_unlocked() {
    if quickshell_missing() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let directory = root.path();
    fs::create_dir_all(directory.join("bin")).unwrap();
    fs::create_dir_all(directory.join("runtime")).unwrap();
    for (from, to) in [
        ("apps/rachi-lock/LockHost.qml", "LockHost.qml"),
        (
            "apps/rachi-lock/tests/probe_granted.qml",
            "probe_granted.qml",
        ),
    ] {
        fs::copy(repository_file(from), directory.join(to)).unwrap();
    }
    let fake = directory.join("bin/rachi-lock-bridge");
    fs::write(&fake, FAKE_BRIDGE_DYING_AFTER_GRANTED).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let log = directory.join("bridge.log");

    let probe = Probe::start_with(directory, &log, "probe_granted.qml");
    wait_until("a second bridge is told the session is unlocked", || {
        let bridges = started(&log);
        bridges.len() >= 2
            && read_by(&log, bridges[1]).first().map(String::as_str) == Some("unlocked")
    });
    let bridges = started(&log);
    assert!(
        !read_by(&log, bridges[0])
            .iter()
            .any(|line| line == "unlocked"),
        "the first bridge was to die before it read `unlocked`"
    );
    // The second bridge ended as one does that stopped the unit: no third one is started.
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        started(&log),
        bridges,
        "a bridge that ended in order was started again"
    );
    assert_eq!(probe.reports(), ["granted"]);
}
