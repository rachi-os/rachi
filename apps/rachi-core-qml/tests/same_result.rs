//! `same_component_same_result_on_core_and_fixture` (05.2): the same `Probe.qml` shows the same values
//! when `Rachi.Core` fills the `Rachi.Ui` singletons and when the QML fixture host does.
//!
//! The Core side runs in our own binary (the static module is invisible to `qmltestrunner`); it reads a
//! theme file in a temp dir that this test rewrites after every snapshot line, so the file watcher is
//! exercised too. The fixture side is `qml/experiments/tst_probe_snapshot.qml` under `qmltestrunner`.

mod common;

use common::{collect_snapshots, fixture_snapshots, repository_root};
use std::path::Path;
use std::process::{Command, Stdio};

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
    let stderr = child.stderr.take().unwrap();
    let snapshots = collect_snapshots(&mut child, stderr, &theme_file, &fixtures);
    let status = child.wait().unwrap();
    assert!(status.success(), "core binary failed");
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
