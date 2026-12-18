//! The shell host fills the `Theme` singleton of `Rachi.Ui` from the whole checked theme (05.2, 05.6 rule 1),
//! headless: Quickshell offscreen runs `apps/rachi-shell/tests/theme-probe.qml`, whose `ThemeHost` runs the real
//! `rachi theme show` against a sandbox. Nothing of the host's own configuration is read.

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::quickshell::{Probe, quickshell_missing, repository_root, runtime_dir};
use common::{Sandbox, USER_UID};
use serde_json::Value;
use tempfile::TempDir;

struct Session {
    sandbox: Sandbox,
    _scratch: TempDir,
    probe: Probe,
    theme_dir: PathBuf,
}

fn ship_base(sandbox: &Sandbox) -> PathBuf {
    let theme_dir = sandbox.root().join("usr/share/rachi/theme");
    let tokens = repository_root()
        .join("design/tokens")
        .display()
        .to_string();
    let out = theme_dir.display().to_string();
    let output = sandbox.rachi(&["theme", "build", "--tokens", &tokens, "--out", &out]);
    assert!(output.status.success(), "{output:?}");
    theme_dir
}

fn without(text: &str, group: &str, name: &str) -> String {
    let mut theme: Value = serde_json::from_str(text).unwrap();
    theme
        .pointer_mut(group)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove(name)
        .unwrap();
    theme.to_string()
}

fn start(prepare: impl FnOnce(&Sandbox, &PathBuf)) -> Option<Session> {
    if quickshell_missing() {
        return None;
    }
    let sandbox = Sandbox::new();
    let theme_dir = ship_base(&sandbox);
    prepare(&sandbox, &theme_dir);
    let scratch = TempDir::new().unwrap();
    let runtime = runtime_dir(scratch.path());
    let mut command = sandbox.command(USER_UID, &["theme", "show"]);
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
    let root = repository_root();
    let imports = format!(
        "{}:{}",
        root.join("apps/rachi-shell").display(),
        root.join("qml").display()
    );
    let probe = Probe::start(
        "theme-probe.qml",
        &runtime,
        &env,
        &[
            ("RACHI_THEME_COMMAND", serde_json::to_string(&argv).unwrap()),
            ("QML_IMPORT_PATH", imports),
        ],
    );
    Some(Session {
        sandbox,
        _scratch: scratch,
        probe,
        theme_dir,
    })
}

#[test]
fn shell_fills_the_theme_and_keeps_the_previous_one_when_a_key_is_missing() {
    let Some(session) = start(|_, _| {}) else {
        return;
    };
    let first = session.probe.next_matching("loaded 1 ");
    assert!(
        first.starts_with("loaded 1 dark #0b0d10 32 13 0.9 8 "),
        "{first}"
    );

    // A colour with alpha is `#RRGGBBAA` in the theme and in `rachi theme show`; QML reads eight digits as
    // `#AARRGGBB`, so the fill turns one into the other: `state.selected` is #4C8EDB29, the shadow #07090C4D.
    assert!(first.contains(" selected=76,142,219,41 "), "{first}");
    assert!(first.ends_with(" shadow=7,9,12,77"), "{first}");
    let mut show = session.sandbox.command(USER_UID, &["theme", "show"]);
    let shown = show.arg("--json").output().unwrap();
    let shown = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(
        shown.contains("#4C8EDB29"),
        "the command keeps the notation of Theme.json: {shown}"
    );

    // A theme is applied: the user's file appears, the host finds it by asking again.
    let light = fs::read_to_string(session.theme_dir.join("Theme-light.json")).unwrap();
    session
        .sandbox
        .put_in_home(".config/rachi/shell/Theme.json", &light);
    let second = session.probe.next_matching("loaded 2 ");
    assert!(
        second.starts_with("loaded 2 light #edf0f4 32 13 0.9 8 "),
        "{second}"
    );

    // The applied theme loses a key: refused with the key, and the singleton still holds the light theme.
    let broken = without(&light, "/color/fg", "muted");
    session
        .sandbox
        .put_in_home(".config/rachi/shell/Theme.json", &broken);
    let refused = session.probe.next_matching("refused ");
    assert!(
        refused.starts_with("refused light #edf0f4 32 13 0.9 8 "),
        "{refused}"
    );
    assert!(
        refused.contains("theme key missing: color.fg.muted"),
        "{refused}"
    );

    // Repaired with another value: the change of the watched file is loaded.
    let mut repaired: Value = serde_json::from_str(&light).unwrap();
    repaired["component"]["barPanel"]["height"]["m"] = Value::from(36);
    session
        .sandbox
        .put_in_home(".config/rachi/shell/Theme.json", &repaired.to_string());
    let third = session.probe.next_matching("loaded 3 ");
    assert!(third.starts_with("loaded 3 light #edf0f4 36 "), "{third}");
}

#[test]
fn shell_does_not_start_without_a_whole_theme_and_names_the_key() {
    let Some(mut session) = start(|_, theme_dir| {
        let file = theme_dir.join("Theme-dark.json");
        let broken = without(
            &fs::read_to_string(&file).unwrap(),
            "/effects/opacity",
            "bar",
        );
        fs::write(file, broken).unwrap();
    }) else {
        return;
    };
    let refused = session.probe.next_matching("refused ");
    assert!(
        refused.contains("theme key missing: effects.opacity.bar"),
        "{refused}"
    );
    assert_eq!(
        session.probe.exit_code(),
        Some(78),
        "the shell must end, not run without a theme"
    );
}

/// M9 T83: what is not there costs nothing. For this long (more than the 30 s the host used to ask after) the
/// host is left alone and must not run its command nor wake a thread of the shell.
const REST: Duration = Duration::from_secs(32);
const AT_ONCE: Duration = Duration::from_secs(1);

#[test]
fn shell_asks_for_no_theme_while_none_is_applied_and_follows_the_first_one_at_once() {
    let Some(session) = start(|_, _| {}) else {
        return;
    };
    session.probe.next_matching("loaded 1 ");
    assert_eq!(
        session.probe.at_rest(REST),
        (0, 0),
        "(asked, woke) in {REST:?}"
    );

    let light = fs::read_to_string(session.theme_dir.join("Theme-light.json")).unwrap();
    let applied = std::time::Instant::now();
    session
        .sandbox
        .put_in_home(".config/rachi/shell/Theme.json", &light);
    let second = session.probe.next_matching("loaded 2 ");
    let took = applied.elapsed();
    assert!(second.starts_with("loaded 2 light "), "{second}");
    assert!(
        took < AT_ONCE,
        "the first applied theme was followed in {took:?}"
    );
}
