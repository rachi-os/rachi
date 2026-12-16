//! `rachi locale set|reset --session` and `rachi schema locale` in a sandbox (spec 23.1): the user's `locale.toml`
//! is the only file written, and the system locale is never touched.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Sandbox, USER_UID, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

const LANGUAGE_FILE: &str = ".config/rachi/locale.toml";
const OWN_FILE: &str =
    "# mine\nfirst = 1\nlanguage = \"en\" # the old one\n\n[other]\nkey = true\n";

fn language_file(sandbox: &Sandbox) -> PathBuf {
    sandbox.home().join(LANGUAGE_FILE)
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

/// The catalogs of the fixtures (`en`, `ru`) where the packages put theirs.
fn ship_catalogs(sandbox: &Sandbox) {
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/i18n"),
        &sandbox.root().join("usr/share/rachi/i18n"),
    );
}

fn run(sandbox: &Sandbox, arguments: &[&str]) -> std::process::Output {
    sandbox.rachi_as(USER_UID, arguments)
}

fn names_in(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn schema_locale() {
    let sandbox = Sandbox::new();
    let document: Value = assert_json_ok(&run(&sandbox, &["schema", "locale"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_locale", document);
}

#[test]
fn set_writes_the_language_and_keeps_the_rest_of_the_file() {
    let sandbox = Sandbox::new();
    ship_catalogs(&sandbox);
    sandbox.put_in_home(LANGUAGE_FILE, OWN_FILE);
    let system_before = sandbox.files();

    let set = assert_json_ok(
        &run(&sandbox, &["locale", "set", "ru_RU.UTF-8", "--session"]),
        ExitCode::Ok,
    );
    assert_eq!(set["scope"], "session");
    assert_eq!(set["file"], language_file(&sandbox).display().to_string());
    assert_eq!(set["language"], "ru-RU");
    assert_eq!(set["previous"], "en");
    assert_eq!(set["changed"], true);
    assert_eq!(set["dry_run"], false);
    assert_eq!(set["effective"], "ru-RU");
    assert_eq!(set["source"], "user");
    assert_eq!(set["chain"], json!(["ru-RU", "ru", "en"]));
    assert_eq!(set["texts_from"], "ru");

    let written = fs::read_to_string(language_file(&sandbox)).unwrap();
    assert_eq!(
        written,
        OWN_FILE.replace("language = \"en\"", "language = \"ru-RU\"")
    );
    assert_eq!(
        names_in(language_file(&sandbox).parent().unwrap()),
        ["locale.toml"],
        "nothing is left beside the file"
    );
    assert_eq!(sandbox.files(), system_before, "the system is not touched");

    let again = assert_json_ok(
        &run(&sandbox, &["locale", "set", "ru-RU", "--session"]),
        ExitCode::Ok,
    );
    assert_eq!(again["changed"], false);
    assert_eq!(again["previous"], "ru-RU");
    assert_eq!(
        fs::read_to_string(language_file(&sandbox)).unwrap(),
        written
    );

    let shown = assert_json_ok(&run(&sandbox, &["i18n", "show"]), ExitCode::Ok);
    assert_eq!(shown["lang"], "ru-RU");
    assert_eq!(shown["source"], "user");
}

#[test]
fn set_makes_the_file_and_dry_run_makes_nothing() {
    let sandbox = Sandbox::new();
    ship_catalogs(&sandbox);
    let planned = assert_json_ok(
        &run(&sandbox, &["locale", "set", "ru", "--session", "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["changed"], true);
    assert_eq!(planned["language"], "ru");
    assert_eq!(planned["previous"], Value::Null);
    assert!(!sandbox.home().join(".config").exists());

    let set = assert_json_ok(
        &run(&sandbox, &["locale", "set", "ru", "--session"]),
        ExitCode::Ok,
    );
    assert_eq!(set["changed"], true);
    assert_eq!(
        fs::read_to_string(language_file(&sandbox)).unwrap(),
        "language = \"ru\"\n"
    );
}

#[test]
fn set_accepts_a_language_without_a_catalog_and_says_where_the_texts_come_from() {
    let sandbox = Sandbox::new();
    ship_catalogs(&sandbox);
    let set = assert_json_ok(
        &run(&sandbox, &["locale", "set", "de-AT", "--session"]),
        ExitCode::Ok,
    );
    assert_eq!(set["language"], "de-AT");
    assert_eq!(set["chain"], json!(["de-AT", "de", "en"]));
    assert_eq!(set["texts_from"], "en");
    let told = sandbox
        .command(USER_UID, &["locale", "set", "de-AT", "--session"])
        .output()
        .unwrap();
    let text = String::from_utf8(told.stdout).unwrap();
    assert!(
        text.contains("no catalog of de-AT") && text.contains("come from en"),
        "{text}"
    );

    // No catalog at all: the texts are shown as their ids, and the answer says so.
    let bare = Sandbox::new();
    let set = assert_json_ok(
        &run(&bare, &["locale", "set", "ru", "--session"]),
        ExitCode::Ok,
    );
    assert_eq!(set["texts_from"], Value::Null);
}

#[test]
fn set_refuses_what_is_not_a_language_tag() {
    let sandbox = Sandbox::new();
    sandbox.put_in_home(LANGUAGE_FILE, OWN_FILE);
    for tag in ["C", "POSIX", "not a tag", "", "ru/../../x"] {
        let envelope = assert_json_error(
            &run(&sandbox, &["locale", "set", tag, "--session"]),
            &catalog(),
            "input.invalid",
        );
        assert_eq!(envelope.error.details["argument"], "lang", "{tag}");
    }
    assert_eq!(
        fs::read_to_string(language_file(&sandbox)).unwrap(),
        OWN_FILE
    );
}

#[test]
fn the_system_locale_is_out_of_reach() {
    let sandbox = Sandbox::new();
    let before = sandbox.files();
    for command in [
        &["locale", "set", "ru", "--system"][..],
        &["locale", "reset", "--system"],
    ] {
        let envelope = assert_json_error(&run(&sandbox, command), &catalog(), "module.deferred");
        assert_eq!(envelope.error.code, ExitCode::Unsupported);
        assert!(
            envelope.error.message.contains("--session"),
            "{}",
            envelope.error.message
        );
    }
    // Which of the two is meant is never guessed.
    for command in [&["locale", "set", "ru"][..], &["locale", "reset"]] {
        assert_json_error(&run(&sandbox, command), &catalog(), "input.invalid");
    }
    assert_eq!(sandbox.files(), before);
    assert!(!sandbox.home().join(".config").exists());
}

#[test]
fn reset_drops_the_language_and_the_environment_speaks_again() {
    let sandbox = Sandbox::new();
    ship_catalogs(&sandbox);
    let absent = assert_json_ok(
        &run(&sandbox, &["locale", "reset", "--session"]),
        ExitCode::Ok,
    );
    assert_eq!(absent["changed"], false);
    assert!(!sandbox.home().join(".config").exists());

    sandbox.put_in_home(LANGUAGE_FILE, OWN_FILE);
    let planned = assert_json_ok(
        &run(&sandbox, &["locale", "reset", "--session", "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(planned["changed"], true);
    assert_eq!(
        fs::read_to_string(language_file(&sandbox)).unwrap(),
        OWN_FILE
    );

    let mut command = sandbox.command(USER_UID, &["locale", "reset", "--session", "--json"]);
    command.env("LC_ALL", "").env("LANG", "ru_RU.UTF-8");
    let reset = assert_json_ok(&command.output().unwrap(), ExitCode::Ok);
    assert_eq!(reset["language"], Value::Null);
    assert_eq!(reset["previous"], "en");
    assert_eq!(reset["changed"], true);
    assert_eq!(reset["effective"], "ru-RU");
    assert_eq!(reset["source"], "environment");
    assert_eq!(
        fs::read_to_string(language_file(&sandbox)).unwrap(),
        "# mine\nfirst = 1\n\n[other]\nkey = true\n",
        "the file stays, so a shell that watches it sees the change"
    );

    let again = assert_json_ok(
        &run(&sandbox, &["locale", "reset", "--session"]),
        ExitCode::Ok,
    );
    assert_eq!(again["changed"], false);
    assert_eq!(again["effective"], "en");
    assert_eq!(again["source"], "default");
}

#[test]
fn a_file_that_does_not_read_is_never_written_over() {
    let sandbox = Sandbox::new();
    for broken in ["language = \n", "language = 7\n"] {
        sandbox.put_in_home(LANGUAGE_FILE, broken);
        for command in [
            &["locale", "set", "ru", "--session"][..],
            &["locale", "reset", "--session"],
        ] {
            let envelope = assert_json_error(&run(&sandbox, command), &catalog(), "config.invalid");
            assert_eq!(
                envelope.error.details["issues"][0]["file"],
                language_file(&sandbox).display().to_string()
            );
        }
        assert_eq!(fs::read_to_string(language_file(&sandbox)).unwrap(), broken);
    }
}
