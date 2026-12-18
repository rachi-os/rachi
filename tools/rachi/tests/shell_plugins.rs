//! The shell host loads system and user plugins through generations (05.3), headless: Quickshell offscreen runs
//! `apps/rachi-shell/tests/plugins-probe.qml`, whose `PluginHost` runs the real `rachi plugin loads` against a
//! sandbox, and the plugins are fixture QML that print one `PROBE plugin` line when they are created. Nothing
//! of the host's own plugin directories is read.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::quickshell::{Probe, quickshell_missing, runtime_dir};
use common::{Sandbox, USER_UID};
use tempfile::TempDir;

const MANIFEST: &str = r#"{"schemaVersion":1,"id":"ID","version":"VERSION","api":"1","kinds":["desktop-widget"],"entryPoints":{"desktopWidget":"Widget.qml"}}"#;

fn widget(id: &str, text: &str) -> String {
    format!(
        "import QtQml\nQtObject {{ Component.onCompleted: console.log(\"PROBE plugin {id} {text}\") }}\n"
    )
}

fn package(sandbox: &Sandbox, id: &str, version: &str, text: &str) {
    sandbox.package_plugin(id, version, &widget(id, text));
    sandbox.package_plugin_manifest(id, &MANIFEST.replace("ID", id).replace("VERSION", version));
}

fn install_and_enable(sandbox: &Sandbox, id: &str, text: &str) {
    package(sandbox, id, "1.0.0", text);
    sandbox.install_package(id);
    let output = sandbox.rachi(&["plugin", "enable", id]);
    assert!(output.status.success(), "{output:?}");
}

struct Session {
    sandbox: Sandbox,
    scratch: TempDir,
    probe: Probe,
}

impl Session {
    fn loads_dir(&self) -> std::path::PathBuf {
        self.scratch.path().join("runtime/rachi/plugin-loads")
    }

    fn generation_directory(&self, number: u64) -> std::path::PathBuf {
        self.loads_dir().join(format!("g{number}"))
    }
}

fn start(prepare: impl FnOnce(&Sandbox)) -> Option<Session> {
    if quickshell_missing() {
        return None;
    }
    let sandbox = Sandbox::new();
    sandbox.enabled_shell("rachi", &["shell.slots", "shell.qml_host"]);
    prepare(&sandbox);
    let scratch = TempDir::new().unwrap();
    let runtime = runtime_dir(scratch.path());
    let mut command = sandbox.command(USER_UID, &["plugin", "loads"]);
    command.arg("--json");
    let argv: Vec<String> = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|part| part.to_string_lossy().into_owned())
        .collect();
    let env: Vec<(String, Option<String>)> = command
        .get_envs()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.map(|value| value.to_string_lossy().into_owned()),
            )
        })
        .collect();
    let probe = Probe::start(
        "plugins-probe.qml",
        &runtime,
        &env,
        &[(
            "RACHI_PLUGIN_COMMAND",
            serde_json::to_string(&argv).unwrap(),
        )],
    );
    Some(Session {
        sandbox,
        scratch,
        probe,
    })
}

fn number_of(line: &str) -> u64 {
    line.rsplit(' ').next().unwrap().parse().unwrap()
}

fn open_descriptors_under(pid: u32, needle: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(format!("/proc/{pid}/fd")).unwrap().flatten() {
        if let Ok(target) = fs::read_link(entry.path()) {
            found.push(target.display().to_string());
        }
    }
    let maps = fs::read_to_string(format!("/proc/{pid}/maps")).unwrap_or_default();
    found.extend(maps.lines().map(str::to_owned));
    found.retain(|line| line.contains(needle));
    found
}

#[test]
fn directory_without_receipt_is_ignored_by_the_shell() {
    let Some(session) = start(|sandbox| {
        install_and_enable(sandbox, "good.one", "ready");
        sandbox.plugin_directory("stray", "desktop-widget");
        let directory = sandbox.user_plugin_dir("stray");
        fs::write(
            directory.join("Widget.qml"),
            widget("stray", "must not load"),
        )
        .unwrap();
        fs::write(
            directory.join("manifest.json"),
            MANIFEST.replace("ID", "stray").replace("VERSION", "1.0.0"),
        )
        .unwrap();
    }) else {
        return;
    };

    assert_eq!(
        session.probe.next_matching("plugin good.one"),
        "plugin good.one ready"
    );
    let seen = session.probe.drain(Duration::from_secs(2));
    assert!(seen.iter().all(|line| !line.contains("stray")), "{seen:?}");
    assert!(!session.generation_directory(1).join("stray").exists());
}

#[test]
fn revision_change_creates_new_generation() {
    let Some(session) = start(|sandbox| install_and_enable(sandbox, "first", "one")) else {
        return;
    };
    session.probe.next_matching("plugin first");
    assert_eq!(session.probe.next_matching("generation"), "generation 1");

    install_and_enable(&session.sandbox, "second", "two");

    session.probe.next_matching("plugin second");
    let later = number_of(&session.probe.next_matching("generation"));
    assert!(later >= 2, "a revision change made generation {later}");
    assert!(session.generation_directory(later).join("second").exists());
    assert!(session.generation_directory(later).join("first").exists());
}

#[test]
fn update_reloads_qml_without_restart() {
    let Some(mut session) = start(|sandbox| install_and_enable(sandbox, "up", "v1")) else {
        return;
    };
    let pid = session.probe.pid();
    assert_eq!(session.probe.next_matching("plugin up"), "plugin up v1");

    package(&session.sandbox, "up", "1.1.0", "v2");
    session.sandbox.update_package("up");

    assert_eq!(session.probe.next_matching("plugin up"), "plugin up v2");
    assert!(session.probe.alive());
    assert_eq!(session.probe.pid(), pid);
}

#[test]
fn old_generation_directory_removed() {
    let Some(session) = start(|sandbox| install_and_enable(sandbox, "up", "v1")) else {
        return;
    };
    session.probe.next_matching("plugin up");
    let first = number_of(&session.probe.next_matching("generation"));
    package(&session.sandbox, "up", "1.1.0", "v2");
    session.sandbox.update_package("up");
    session.probe.next_matching("plugin up v2");

    let released = number_of(&session.probe.next_matching("released"));
    assert_eq!(released, first);
    assert!(!session.generation_directory(first).exists());
    let pid = session.probe.pid();
    let needle = format!("plugin-loads/g{first}");
    assert_eq!(open_descriptors_under(pid, &needle), Vec::<String>::new());

    package(&session.sandbox, "up", "1.2.0", "v3");
    session.sandbox.update_package("up");
    assert_eq!(session.probe.next_matching("plugin up"), "plugin up v3");
    assert!(Path::new(&session.loads_dir()).exists());
}

#[test]
fn first_plugin_of_an_empty_session_is_loaded() {
    let Some(session) = start(|_| {}) else {
        return;
    };
    assert_eq!(session.probe.next_matching("generation"), "generation 1");

    install_and_enable(&session.sandbox, "late", "arrived");

    assert_eq!(
        session.probe.next_matching("plugin late"),
        "plugin late arrived"
    );
}

/// M9 T83: what is not there costs nothing. For this long (more than the 30 s the host used to ask after) the
/// host is left alone and must not run its command nor wake a thread of the shell.
const REST: Duration = Duration::from_secs(32);
const AT_ONCE: Duration = Duration::from_secs(1);

#[test]
fn shell_asks_for_no_plugins_while_none_is_installed_and_loads_the_first_one_at_once() {
    let Some(session) = start(|_| {}) else {
        return;
    };
    assert_eq!(session.probe.next_matching("generation"), "generation 1");
    assert_eq!(
        session.probe.at_rest(REST),
        (0, 0),
        "(asked, woke) in {REST:?}"
    );

    install_and_enable(&session.sandbox, "late", "arrived");
    let installed = std::time::Instant::now();
    assert_eq!(
        session.probe.next_matching("plugin late"),
        "plugin late arrived"
    );
    let took = installed.elapsed();
    assert!(took < AT_ONCE, "the first plugin was loaded in {took:?}");
}
