//! Helpers shared by the host-comparison tests.

#[path = "../../../../tests/support/isolation.rs"]
pub mod isolation;

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc;
use std::time::Duration;

pub const LINE_TIMEOUT: Duration = Duration::from_secs(30);

pub fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

pub fn snapshots_in(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            line.find("SNAPSHOT ")
                .map(|at| line[at + 9..].trim().to_owned())
        })
        .collect()
}

/// Where Qt keeps its tools, asked from `qmake6` so no install path is written here.
pub fn qt_tool(name: &str) -> String {
    let output = Command::new("qmake6")
        .args(["-query", "QT_INSTALL_BINS"])
        .output()
        .expect("qmake6 runs in the development container");
    let bins = String::from_utf8(output.stdout).expect("qmake6 prints UTF-8");
    format!("{}/{name}", bins.trim())
}

pub fn fixture_snapshots(root: &Path) -> Vec<String> {
    let runner = std::env::var("QMLTESTRUNNER").unwrap_or_else(|_| qt_tool("qmltestrunner"));
    let scratch = isolation::Scratch::new("qmltest");
    let mut command = Command::new(runner);
    isolation::isolate(&mut command, scratch.path());
    let output = command
        .current_dir(root)
        .env("QT_FORCE_STDERR_LOGGING", "1")
        .env("QML_XHR_ALLOW_FILE_READ", "1")
        .args([
            "-import",
            "qml",
            "-input",
            "qml/experiments/tst_probe_snapshot.qml",
        ])
        .output()
        .expect("qmltestrunner starts");
    let text = String::from_utf8_lossy(&output.stdout).to_string()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "qmltestrunner failed:\n{text}");
    snapshots_in(&text)
}

pub fn replace_theme(theme_file: &Path, fixture: &Path) {
    let staged = theme_file.with_extension("next");
    std::fs::copy(fixture, &staged).unwrap();
    std::fs::rename(staged, theme_file).unwrap();
}

/// Reads SNAPSHOT lines from `output` until three arrived; after each one the next fixture replaces the
/// theme file (dark, then light, then the one with a missing key).
pub fn collect_snapshots(
    child: &mut Child,
    output: impl Read + Send + 'static,
    theme_file: &Path,
    fixtures: &Path,
) -> Vec<String> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let next_files = ["Theme-light.json", "Theme-missing-key.json"];
    let mut snapshots = Vec::new();
    let mut log = String::new();
    while snapshots.len() < 3 {
        let Ok(line) = receiver.recv_timeout(LINE_TIMEOUT) else {
            child.kill().ok();
            panic!("no snapshot line in time; output so far:\n{log}");
        };
        log.push_str(&line);
        log.push('\n');
        if let Some(snapshot) = snapshots_in(&line).pop() {
            snapshots.push(snapshot);
            if let Some(next) = next_files.get(snapshots.len() - 1) {
                replace_theme(theme_file, &fixtures.join(next));
            }
        }
    }
    snapshots
}
