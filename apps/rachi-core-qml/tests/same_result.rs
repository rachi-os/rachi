//! `same_component_same_result_on_core_and_fixture` (05.2): the same `Probe.qml` shows the same values
//! when `Rachi.Core` fills the `Rachi.Ui` singletons and when the QML fixture host does.
//!
//! The Core side runs in our own binary (the static module is invisible to `qmltestrunner`); it reads a
//! theme file in a temp dir that this test rewrites after every snapshot line, so the file watcher is
//! exercised too. The fixture side is `qml/experiments/tst_probe_snapshot.qml` under `qmltestrunner`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const LINE_TIMEOUT: Duration = Duration::from_secs(30);

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn snapshots_in(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            line.find("SNAPSHOT ")
                .map(|at| line[at + 9..].trim().to_owned())
        })
        .collect()
}

/// Where Qt keeps its tools, asked from `qmake6` so no install path is written here.
fn qt_tool(name: &str) -> String {
    let output = Command::new("qmake6")
        .args(["-query", "QT_INSTALL_BINS"])
        .output()
        .expect("qmake6 runs in the development container");
    let bins = String::from_utf8(output.stdout).expect("qmake6 prints UTF-8");
    format!("{}/{name}", bins.trim())
}

fn fixture_snapshots(root: &Path) -> Vec<String> {
    let runner = std::env::var("QMLTESTRUNNER").unwrap_or_else(|_| qt_tool("qmltestrunner"));
    let output = Command::new(runner)
        .current_dir(root)
        .env("QT_QPA_PLATFORM", "offscreen")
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

fn replace_theme(theme_file: &Path, fixture: &Path) {
    let staged = theme_file.with_extension("next");
    std::fs::copy(fixture, &staged).unwrap();
    std::fs::rename(staged, theme_file).unwrap();
}

fn core_snapshots(root: &Path) -> Vec<String> {
    let fixtures = root.join("qml/experiments/fixtures");
    let dir = std::env::temp_dir().join(format!("rachi-core-same-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let theme_file = dir.join("Theme.json");
    std::fs::copy(fixtures.join("Theme.json"), &theme_file).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_rachi-core-qml"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("QT_FORCE_STDERR_LOGGING", "1")
        .env("QML_IMPORT_PATH", root.join("qml"))
        .args(["tests/core_probe.qml".as_ref(), theme_file.as_os_str()])
        .stderr(Stdio::piped())
        .spawn()
        .expect("rachi-core-qml starts");
    let (sender, receiver) = mpsc::channel();
    let stderr = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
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
                replace_theme(&theme_file, &fixtures.join(next));
            }
        }
    }
    let status = child.wait().unwrap();
    assert!(status.success(), "core binary failed:\n{log}");
    std::fs::remove_dir_all(&dir).ok();
    snapshots
}

#[test]
fn same_component_same_result_on_core_and_fixture() {
    let root = repository_root();
    let fixture = fixture_snapshots(&root);
    let core = core_snapshots(&root);
    assert_eq!(fixture.len(), 3, "fixture snapshots: {fixture:?}");
    assert_eq!(core, fixture);
}
