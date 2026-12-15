//! `rachi i18n check|build|show` and `rachi schema i18n` in a sandbox, on the catalogs of the repository and on
//! fixtures. Nothing reaches the user's configuration.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::{Value, json};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/i18n")
}

/// The catalogs every package of the repository ships, as `scripts/build-package.sh` hands them over.
fn shipped() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    vec![root.join("apps/rachi-shell/i18n"), gallery().join("i18n")]
}

fn gallery() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qml/gallery")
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

/// The fixtures where the packages put catalogs, changed by `change`.
fn ship(sandbox: &Sandbox, change: impl FnOnce(&Path)) {
    let target = sandbox.root().join("usr/share/rachi/i18n");
    copy(&fixtures(), &target);
    change(&target);
}

fn run(sandbox: &Sandbox, arguments: &[&str]) -> std::process::Output {
    sandbox.rachi(arguments)
}

#[test]
fn schema_i18n() {
    let sandbox = Sandbox::new();
    let document: Value = assert_json_ok(&run(&sandbox, &["schema", "i18n"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_i18n", document);
}

#[test]
fn the_catalogs_of_the_repository_hold() {
    let sandbox = Sandbox::new();
    for directory in shipped().into_iter().chain([fixtures()]) {
        let directory = directory.display().to_string();
        let checked = assert_json_ok(
            &run(&sandbox, &["i18n", "check", "--dir", &directory]),
            ExitCode::Ok,
        );
        assert_eq!(checked["full"], json!(["en", "ru"]));
        assert_eq!(
            checked["languages"]["en"], checked["languages"]["ru"],
            "{checked}"
        );
        assert_ne!(
            checked["languages"]["en"], 0,
            "{directory} holds no message"
        );
    }
}

#[test]
fn check_refuses_a_missing_id_and_other_arguments_and_broken_syntax() {
    let sandbox = Sandbox::new();
    ship(&sandbox, |target| {
        let file = target.join("ru/probe.ftl");
        let text = fs::read_to_string(&file).unwrap();
        let changed = text
            .replace("only-english = Только по-английски\n", "broken = { $name\n")
            .replace("Привет, { $name }", "Привет, { $user }");
        fs::write(file, changed).unwrap();
    });
    let error = assert_json_error(
        &run(&sandbox, &["i18n", "check"]),
        &catalog(),
        "input.invalid",
    );
    let lines: Vec<&str> = error.error.details["value"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap())
        .collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].contains("ru/probe.ftl ru: line 10: "), "{lines:?}");
    assert_eq!(lines[1], "ru only-english: missing");
    assert_eq!(
        lines[2],
        "ru greeting: names the arguments [$user], the en catalog names [$name]"
    );
}

#[test]
fn build_writes_one_file_per_language_under_out_and_only_there() {
    let sandbox = Sandbox::new();
    ship(&sandbox, |_| {});
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("catalogs").display().to_string();
    let planned = assert_json_ok(
        &run(&sandbox, &["i18n", "build", "--out", &target, "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(planned["catalogs"][0]["changed"], true);
    assert!(!out.path().join("catalogs").exists(), "--dry-run wrote");

    assert_json_ok(
        &run(&sandbox, &["i18n", "build", "--out", &target]),
        ExitCode::Ok,
    );
    let russian: Value =
        serde_json::from_str(&fs::read_to_string(out.path().join("catalogs/ru.json")).unwrap())
            .unwrap();
    assert_eq!(russian["format"], 1);
    assert_eq!(russian["lang"], "ru");
    assert_eq!(
        russian["messages"]["greeting"],
        "Привет, { $name }, это RachiOS"
    );
    assert_eq!(
        russian["messages"]["windows"]["when"]["few"],
        "{ $count } окна на { $output }"
    );
    assert!(out.path().join("catalogs/en.json").exists());
    let again = assert_json_ok(
        &run(&sandbox, &["i18n", "build", "--out", &target]),
        ExitCode::Ok,
    );
    assert_eq!(again["catalogs"][0]["changed"], false);
    assert!(
        !sandbox.home().exists(),
        "i18n build made {}",
        sandbox.home().display()
    );
}

#[test]
fn build_refuses_catalogs_that_do_not_hold() {
    let sandbox = Sandbox::new();
    ship(&sandbox, |target| {
        fs::remove_file(target.join("ru/probe.ftl")).unwrap()
    });
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("catalogs").display().to_string();
    assert_json_error(
        &run(&sandbox, &["i18n", "build", "--out", &target]),
        &catalog(),
        "input.invalid",
    );
    assert!(!out.path().join("catalogs").exists());
}

#[test]
fn show_follows_the_argument_then_the_users_file_then_the_environment() {
    let sandbox = Sandbox::new();
    ship(&sandbox, |_| {});
    // The sandbox runs with LANG=C: not a language, so English.
    let default = assert_json_ok(&run(&sandbox, &["i18n", "show"]), ExitCode::Ok);
    assert_eq!(
        (&default["lang"], &default["source"]),
        (&json!("en"), &json!("default"))
    );
    assert_eq!(default["pending"], true);
    assert_eq!(default["messages"]["only-english"], "Only in English");
    assert_eq!(default["problems"], json!([]));

    let from_environment = sandbox
        .command(common::USER_UID, &["i18n", "show", "--json"])
        .env("LC_ALL", "")
        .env("LC_MESSAGES", "ru_RU.UTF-8")
        .env("LANG", "en_US.UTF-8")
        .output()
        .unwrap();
    let environment = assert_json_ok(&from_environment, ExitCode::Ok);
    assert_eq!(environment["source"], "environment");
    assert_eq!(environment["chain"], json!(["ru-RU", "ru", "en"]));
    assert_eq!(
        environment["messages"]["only-english"],
        "Только по-английски"
    );

    sandbox.put_in_home(".config/rachi/locale.toml", "language = \"ru\"\n");
    let user = assert_json_ok(&run(&sandbox, &["i18n", "show"]), ExitCode::Ok);
    assert_eq!(
        (&user["lang"], &user["source"]),
        (&json!("ru"), &json!("user"))
    );
    assert_eq!(user["pending"], false);
    let watch: Vec<&str> = user["watch"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file.as_str().unwrap())
        .collect();
    assert_eq!(watch.len(), 3, "{watch:?}");
    assert!(watch[0].ends_with(".config/rachi/locale.toml"), "{watch:?}");
    assert!(
        watch[1].ends_with("i18n/en/probe.ftl") && watch[2].ends_with("i18n/ru/probe.ftl"),
        "{watch:?}"
    );
    assert_eq!(user["plurals"]["ru"][2], "few");

    let argument = assert_json_ok(
        &run(&sandbox, &["i18n", "show", "--lang", "en-GB"]),
        ExitCode::Ok,
    );
    assert_eq!(argument["chain"], json!(["en-GB", "en"]));
    assert_eq!(
        argument["messages"]["greeting"],
        "Hello, { $name }, this is RachiOS"
    );
    assert_json_error(
        &run(&sandbox, &["i18n", "show", "--lang", "not a tag"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn show_never_fails_over_a_catalog_or_the_users_file() {
    let sandbox = Sandbox::new();
    // No catalog at all: an empty answer that says so.
    let empty = assert_json_ok(&run(&sandbox, &["i18n", "show"]), ExitCode::Ok);
    assert_eq!(empty["messages"], json!({}));
    assert!(
        empty["problems"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("no catalog"),
        "{empty}"
    );

    // A broken Russian message comes from English, the whole ones stay Russian; a broken user's file is named
    // and the environment answers.
    ship(&sandbox, |target| {
        let file = target.join("ru/probe.ftl");
        let text = fs::read_to_string(&file).unwrap();
        fs::write(file, text.replace("Привет, { $name }", "Привет, { $name")).unwrap();
    });
    sandbox.put_in_home(".config/rachi/locale.toml", "language = [\n");
    let output = sandbox
        .command(common::USER_UID, &["i18n", "show", "--json"])
        .env("LC_ALL", "ru_RU.UTF-8")
        .output()
        .unwrap();
    let shown = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(shown["source"], "environment");
    assert_eq!(
        shown["messages"]["greeting"],
        "Hello, { $name }, this is RachiOS"
    );
    assert_eq!(shown["messages"]["only-english"], "Только по-английски");
    let problems = shown["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0]["file"]
            .as_str()
            .unwrap()
            .ends_with("locale.toml"),
        "{problems:?}"
    );
    assert!(
        problems[1]["message"]
            .as_str()
            .unwrap()
            .starts_with("line 3: "),
        "{problems:?}"
    );
}

/// The gallery reads catalogs built of its `.ftl`; the built files are in the repository and must be current.
/// Rebuild: `rachi i18n build --dir qml/gallery/i18n --out qml/gallery/fixtures`.
#[test]
fn the_fixtures_of_the_gallery_are_built_of_its_catalogs() {
    let sandbox = Sandbox::new();
    let out = tempfile::tempdir().unwrap();
    let catalogs = gallery().join("i18n").display().to_string();
    let target = out.path().display().to_string();
    let built = assert_json_ok(
        &run(
            &sandbox,
            &["i18n", "build", "--dir", &catalogs, "--out", &target],
        ),
        ExitCode::Ok,
    );
    assert_eq!(built["catalogs"].as_array().unwrap().len(), 2, "{built}");
    for language in ["en", "ru"] {
        let name = format!("{language}.json");
        assert_eq!(
            fs::read_to_string(gallery().join("fixtures").join(&name)).unwrap(),
            fs::read_to_string(out.path().join(&name)).unwrap(),
            "qml/gallery/fixtures/{name} is not what its catalogs build"
        );
    }
}
