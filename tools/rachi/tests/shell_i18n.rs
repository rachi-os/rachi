//! The shell host fills the `I18n` singleton of `Rachi.Ui` with the catalog of the user's language (05.2, 23.2),
//! headless: Quickshell offscreen runs `apps/rachi-shell/tests/i18n-probe.qml`, whose `I18nHost` runs the real
//! `rachi i18n show` against a sandbox. Nothing of the host's own configuration is read.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::quickshell::{Probe, quickshell_missing, repository_root, runtime_dir};
use common::{Sandbox, USER_UID};
use rachi_i18n::Tree;
use serde_json::{Map, Value, json};
use tempfile::TempDir;

const LANGUAGE_FILE: &str = ".config/rachi/locale.toml";

struct Session {
    sandbox: Sandbox,
    _scratch: TempDir,
    probe: Probe,
    catalogs: PathBuf,
}

fn copy(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::create_dir_all(to).unwrap();
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// What `i18n-probe.qml` binds, said by the Rust side of the same rule.
fn said(catalogs: &Path, language: &str) -> String {
    let catalog = rachi_i18n::catalog(&Tree::read(&[catalogs.to_owned()]), language);
    let with = |value: Value| -> Map<String, Value> { value.as_object().unwrap().clone() };
    [
        catalog.lang.clone(),
        catalog.format("greeting", &with(json!({"name": "Ann"}))),
        catalog.format("windows", &with(json!({"count": 3, "output": "DP-1"}))),
        catalog.format("windows", &with(json!({"count": 21, "output": "DP-1"}))),
        catalog.format("only-english", &Map::new()),
        catalog.format("no-such-id", &Map::new()),
    ]
    .join(" | ")
}

fn start_with(command_of: impl FnOnce(Vec<String>) -> Vec<String>) -> Option<Session> {
    if quickshell_missing() {
        return None;
    }
    let sandbox = Sandbox::new();
    let catalogs = sandbox.root().join("usr/share/rachi/i18n");
    copy(
        &repository_root().join("tools/rachi/tests/fixtures/i18n"),
        &catalogs,
    );
    let scratch = TempDir::new().unwrap();
    let runtime = runtime_dir(scratch.path());
    let mut command = sandbox.command(USER_UID, &["i18n", "show"]);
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
        "i18n-probe.qml",
        &runtime,
        &env,
        &[
            (
                "RACHI_I18N_COMMAND",
                serde_json::to_string(&command_of(argv)).unwrap(),
            ),
            ("QML_IMPORT_PATH", imports),
        ],
    );
    Some(Session {
        sandbox,
        _scratch: scratch,
        probe,
        catalogs,
    })
}

#[test]
fn shell_fills_the_strings_and_refills_them_when_the_language_or_a_catalog_changes() {
    let Some(session) = start_with(|argv| argv) else {
        return;
    };
    // The sandbox says no language (LANG=C): English.
    let english = said(&session.catalogs, "en");
    assert_eq!(
        english,
        "en | Hello, Ann, this is RachiOS | 3 windows on DP-1 | 21 windows on DP-1 | Only in English | no-such-id"
    );
    assert_eq!(
        session.probe.next_matching("loaded 1 "),
        format!("loaded 1 0 {english}")
    );

    // The user chooses Russian: the file appears, the host finds it by asking again, and what is bound to
    // `I18n.t` changes in the running shell.
    session
        .sandbox
        .put_in_home(LANGUAGE_FILE, "language = \"ru\"\n");
    let russian = said(&session.catalogs, "ru");
    assert_eq!(
        russian,
        "ru | Привет, Ann, это RachiOS | 3 окна на DP-1 | 21 окно на DP-1 | Только по-английски | no-such-id"
    );
    assert_eq!(
        session.probe.next_matching("loaded 2 "),
        format!("loaded 2 0 {russian}")
    );

    // A Russian message breaks: the watched catalog is read again, that one message is English, the rest stays.
    let file = session.catalogs.join("ru/probe.ftl");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("Привет, { $name }", "Привет, { $name")).unwrap();
    assert_eq!(
        session.probe.next_matching("loaded 3 "),
        "loaded 3 1 ru | Hello, Ann, this is RachiOS | 3 окна на DP-1 | 21 окно на DP-1 | Только по-английски | no-such-id"
    );

    // Back to English through the now watched language file.
    session
        .sandbox
        .put_in_home(LANGUAGE_FILE, "language = \"en\"\n");
    assert_eq!(
        session.probe.next_matching("loaded 4 "),
        format!("loaded 4 0 {english}")
    );
}

#[test]
fn shell_runs_on_with_ids_when_the_command_gives_no_catalog() {
    let Some(mut session) = start_with(|_| vec!["sh".into(), "-c".into(), "echo nonsense".into()])
    else {
        return;
    };
    let refused = session.probe.next_matching("refused ");
    assert!(
        refused
            .starts_with("refused  | greeting | windows | windows | only-english | no-such-id | "),
        "{refused}"
    );
    assert!(
        session
            .probe
            .drain(Duration::from_millis(700))
            .iter()
            .all(|line| line.starts_with("refused "))
    );
    assert!(
        session.probe.alive(),
        "the shell must not end over its translations"
    );
}

/// The command a person or an agent types, against the same sandbox the shell reads.
fn locale(session: &Session, arguments: &[&str]) -> Value {
    let mut command = vec!["locale"];
    command.extend(arguments);
    let output = session
        .sandbox
        .command(USER_UID, &command)
        .arg("--json")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn shell_follows_rachi_locale_set_without_a_restart() {
    let Some(mut session) = start_with(|argv| argv) else {
        return;
    };
    let english = said(&session.catalogs, "en");
    let russian = said(&session.catalogs, "ru");
    assert_eq!(
        session.probe.next_matching("loaded 1 "),
        format!("loaded 1 0 {english}")
    );

    // The file does not exist yet: the command makes it, the running shell finds it.
    assert_eq!(
        locale(&session, &["set", "ru", "--session"])["changed"],
        true
    );
    assert_eq!(
        session.probe.next_matching("loaded 2 "),
        format!("loaded 2 0 {russian}")
    );

    // The same language again writes nothing and the shell draws nothing again.
    assert_eq!(
        locale(&session, &["set", "ru", "--session"])["changed"],
        false
    );
    assert!(
        session
            .probe
            .drain(Duration::from_millis(700))
            .iter()
            .all(|line| !line.starts_with("loaded ")),
    );

    // Back to the language of the environment (the sandbox says none: English). The file is replaced as a
    // whole, and the watch of the shell must survive that.
    assert_eq!(locale(&session, &["reset", "--session"])["changed"], true);
    assert_eq!(
        session.probe.next_matching("loaded 3 "),
        format!("loaded 3 0 {english}")
    );

    // And a second replacement of the watched file is seen as well.
    assert_eq!(
        locale(&session, &["set", "ru", "--session"])["changed"],
        true
    );
    assert_eq!(
        session.probe.next_matching("loaded 4 "),
        format!("loaded 4 0 {russian}")
    );
    assert!(session.probe.alive());
}

/// M9 T83: what is not there costs nothing. For this long (more than the 30 s the host used to ask after) the
/// host is left alone and must not run its command nor wake a thread of the shell.
const REST: Duration = Duration::from_secs(32);
const AT_ONCE: Duration = Duration::from_secs(1);

#[test]
fn shell_asks_for_no_language_while_none_is_chosen_and_follows_the_first_choice_at_once() {
    let Some(session) = start_with(|argv| argv) else {
        return;
    };
    let russian = said(&session.catalogs, "ru");
    session.probe.next_matching("loaded 1 ");
    assert_eq!(
        session.probe.at_rest(REST),
        (0, 0),
        "(asked, woke) in {REST:?}"
    );

    let chosen = std::time::Instant::now();
    assert_eq!(
        locale(&session, &["set", "ru", "--session"])["changed"],
        true
    );
    let second = session.probe.next_matching("loaded 2 ");
    let took = chosen.elapsed();
    assert_eq!(second, format!("loaded 2 0 {russian}"));
    assert!(
        took < AT_ONCE,
        "the first choice of a language was followed in {took:?}"
    );
}
