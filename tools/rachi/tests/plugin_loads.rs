//! `rachi plugin loads` through the binary: what the shell host runs to learn the plugins it loads
//! (05.3), against the sandbox's places and a runtime directory of its own.

mod common;

use std::path::{Path, PathBuf};

use common::plugin::BAR_WIDGET;
use common::{Sandbox, USER_UID};
use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use rachi_plugin::receipt::{self, Receipt};
use serde_json::Value;
use tempfile::TempDir;

fn loads(sandbox: &Sandbox, runtime: &Path, extra: &[&str]) -> Value {
    let mut arguments = vec!["plugin", "loads"];
    arguments.extend_from_slice(extra);
    let mut command = sandbox.command(USER_UID, &arguments);
    command.arg("--json").env("XDG_RUNTIME_DIR", runtime);
    assert_json_ok(&command.output().unwrap(), ExitCode::Ok)
}

fn files(report: &Value) -> Vec<String> {
    report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let file = Path::new(entry["file"].as_str().unwrap());
            let id = entry["plugin"].as_str().unwrap();
            let generation = file.parent().unwrap().parent().unwrap();
            format!("{}/{id}", generation.file_name().unwrap().to_string_lossy())
        })
        .collect()
}

fn install_enabled(sandbox: &Sandbox, id: &str) {
    sandbox.package_plugin(id, "1.0.0", "Item {}\n");
    sandbox.package_plugin_manifest(id, BAR_MANIFEST.replace("ID", id).as_str());
    sandbox.install_package(id);
    let output = sandbox.rachi(&["plugin", "enable", id]);
    assert!(output.status.success(), "{output:?}");
}

const BAR_MANIFEST: &str = r#"{"schemaVersion":1,"id":"ID","version":"1.0.0","api":"1","kinds":["service"],"entryPoints":{}}"#;

fn runtime() -> TempDir {
    TempDir::new().unwrap()
}

#[test]
fn loads_nothing_before_anything_is_installed() {
    let sandbox = Sandbox::new();
    let runtime = runtime();
    let report = loads(&sandbox, runtime.path(), &[]);
    assert_eq!(report["entries"], Value::Array(Vec::new()));
    assert_eq!(report["generation"], 1);
    // M9 T83: no revision.json exists yet, so the answer names for each the first path on the way to it that
    // does not exist; the first installed plugin is seen by a watch and nothing asks again from time to time.
    let watch: Vec<PathBuf> = report["watch"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| PathBuf::from(entry.as_str().unwrap()))
        .collect();
    assert!(!watch.is_empty(), "{watch:?}");
    assert!(watch.iter().all(|entry| !entry.exists()), "{watch:?}");
    assert!(
        watch
            .iter()
            .all(|entry| entry.parent().is_some_and(Path::is_dir)),
        "{watch:?}"
    );
    let home = sandbox.home();
    let whole = home.parent().unwrap();
    assert!(
        watch.iter().all(|entry| entry.starts_with(whole)),
        "{watch:?}"
    );
    assert_eq!(report["pending"], true);
}

#[test]
fn only_enabled_plugins_with_a_receipt_are_loaded() {
    let sandbox = Sandbox::new();
    sandbox.enabled_shell("rachi", &["shell.slots", "shell.qml_host", "shell.bar"]);
    sandbox.install_plugin("enabled.one", BAR_WIDGET, "1.0.0");
    sandbox.install_plugin("not.enabled", BAR_WIDGET, "1.0.0");
    sandbox.plugin_directory("stray", BAR_WIDGET);
    let output = sandbox.rachi(&["plugin", "enable", "enabled.one"]);
    assert!(output.status.success(), "{output:?}");
    let runtime = runtime();
    let report = loads(&sandbox, runtime.path(), &[]);
    assert_eq!(
        files(&report),
        Vec::<String>::new(),
        "no entry file is declared"
    );
    let installed: Vec<&str> = report["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|plugin| plugin.as_str().unwrap())
        .collect();
    assert_eq!(installed, ["enabled.one"]);
}

#[test]
fn a_new_revision_makes_a_new_generation_and_release_removes_the_old() {
    let sandbox = Sandbox::new();
    install_enabled(&sandbox, "first");
    let runtime = runtime();
    let first = loads(&sandbox, runtime.path(), &[]);
    assert_eq!(first["generation"], 1);
    assert_eq!(loads(&sandbox, runtime.path(), &[])["changed"], false);

    install_enabled(&sandbox, "second");
    let second = loads(&sandbox, runtime.path(), &[]);
    assert_eq!(second["generation"], 2);
    assert_eq!(second["changed"], true);
    let directory = runtime.path().join("rachi/plugin-loads");
    assert!(directory.join("g1").exists(), "kept until released");

    let released = loads(&sandbox, runtime.path(), &["--release", "1"]);
    assert_eq!(released["released"], serde_json::json!([1]));
    assert!(!directory.join("g1").exists());
    assert!(directory.join("g2/second").exists());
}

#[test]
fn a_system_plugin_loads_and_an_unknown_place_does_not() {
    let sandbox = Sandbox::new();
    let system = sandbox.root().join("var/lib/rachi/plugins");
    let directory = sandbox.root().join("usr/share/rachi/plugins/sys.one");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("manifest.json"),
        BAR_MANIFEST.replace("ID", "sys.one"),
    )
    .unwrap();
    let made =
        Receipt::of_directory("sys.one", "1.0.0", &directory, vec!["service".into()]).unwrap();
    receipt::write(&system, &made).unwrap();
    sandbox.put_in_home(
        ".local/state/rachi/plugins-enabled.json",
        r#"{"schemaVersion":1,"enabled":["sys.one"]}"#,
    );
    let runtime = runtime();
    let report = loads(&sandbox, runtime.path(), &[]);
    assert_eq!(report["plugins"], serde_json::json!(["sys.one"]));

    std::fs::write(system.join("revision.json"), "{").unwrap();
    let other = TempDir::new().unwrap();
    let report = loads(&sandbox, other.path(), &[]);
    assert_eq!(
        report["plugins"],
        serde_json::json!([]),
        "a corrupt revision.json distrusts its place"
    );
}
