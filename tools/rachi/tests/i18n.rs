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

/// What `report` tells the shell to watch.
fn watch_of(report: &Value) -> Vec<PathBuf> {
    report["watch"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| PathBuf::from(entry.as_str().unwrap()))
        .collect()
}

/// M9 T83: while the user's language file is absent the answer names the first path on the way to it that
/// does not exist, so the first `rachi locale set` is seen by a watch and nothing asks again from time to time.
#[test]
fn show_names_where_the_users_language_file_will_appear() {
    let sandbox = Sandbox::new();
    ship(&sandbox, |_| {});
    let file = sandbox.home().join(".config/rachi/locale.toml");
    fs::create_dir_all(sandbox.home()).unwrap();
    let default = assert_json_ok(&run(&sandbox, &["i18n", "show"]), ExitCode::Ok);
    assert_eq!(watch_of(&default)[0], sandbox.home().join(".config"));

    sandbox.put_in_home(".config/rachi/locale.toml", "language = \"ru\"\n");
    let user = assert_json_ok(&run(&sandbox, &["i18n", "show"]), ExitCode::Ok);
    assert_eq!(watch_of(&user)[0], file);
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

/// German with one message of four, and an English component Russian lacks.
fn uneven(target: &Path) {
    fs::create_dir_all(target.join("de")).unwrap();
    fs::write(target.join("de/probe.ftl"), "greeting = Hallo, { $name }\n").unwrap();
    fs::write(target.join("en/extra.ftl"), "bye = Bye\n").unwrap();
}

#[test]
fn list_names_the_languages_found_and_the_one_in_force() {
    let sandbox = Sandbox::new();
    ship(&sandbox, uneven);
    sandbox.put_in_home(".config/rachi/locale.toml", "language = \"de-AT\"\n");
    let before = sandbox.files();
    let listed = assert_json_ok(&run(&sandbox, &["i18n", "list"]), ExitCode::Ok);
    assert_eq!(listed["lang"], "de-AT");
    assert_eq!(listed["source"], "user");
    assert_eq!(listed["chain"], json!(["de-AT", "de", "en"]));
    assert_eq!(
        listed["locales"],
        json!([
            {"locale": "de", "messages": 1, "components": ["probe"], "required": false, "in_chain": true},
            {"locale": "en", "messages": 4, "components": ["extra", "probe"], "required": true, "in_chain": true},
            {"locale": "ru", "messages": 3, "components": ["probe"], "required": true, "in_chain": false},
        ])
    );
    assert_eq!(listed["packages"], json!([]));
    assert_eq!(sandbox.files(), before);

    // A language pack is a module of kind `locale` (23.1).
    sandbox.put(
        "usr/share/rachi/modules/locale/de.toml",
        "id = \"de\"\nkind = \"locale\"\ncontract = 1\n",
    );
    let listed = assert_json_ok(&run(&sandbox, &["i18n", "list"]), ExitCode::Ok);
    assert_eq!(listed["packages"], json!(["locale.de"]));

    // A system without catalogs has nothing to list, and that is no error.
    let bare = assert_json_ok(&run(&Sandbox::new(), &["i18n", "list"]), ExitCode::Ok);
    assert_eq!(bare["locales"], json!([]));
    assert_eq!(bare["lang"], "en");
}

#[test]
fn status_counts_the_coverage_by_language_and_component() {
    let sandbox = Sandbox::new();
    ship(&sandbox, uneven);
    let status = assert_json_ok(&run(&sandbox, &["i18n", "status"]), ExitCode::Ok);
    assert_eq!(status["reference"], "en");
    assert_eq!(status["full"], json!(["en", "ru"]));
    assert_eq!(
        status["locales"],
        json!([
            {"locale": "de", "required": false, "messages": 1, "total": 4, "coverage": 25, "components": [
                {"component": "extra", "messages": 0, "total": 1, "missing": ["bye"]},
                {"component": "probe", "messages": 1, "total": 3, "missing": ["only-english", "windows"]},
            ]},
            {"locale": "en", "required": true, "messages": 4, "total": 4, "coverage": 100, "components": [
                {"component": "extra", "messages": 1, "total": 1, "missing": []},
                {"component": "probe", "messages": 3, "total": 3, "missing": []},
            ]},
            {"locale": "ru", "required": true, "messages": 3, "total": 4, "coverage": 75, "components": [
                {"component": "extra", "messages": 0, "total": 1, "missing": ["bye"]},
                {"component": "probe", "messages": 3, "total": 3, "missing": []},
            ]},
        ])
    );
    assert_eq!(status["problems"], json!([]));

    // A message that does not read is not counted and is named.
    let broken = Sandbox::new();
    ship(&broken, |target| {
        let file = target.join("ru/probe.ftl");
        let text = fs::read_to_string(&file).unwrap();
        fs::write(
            &file,
            text.replace("Привет, { $name }", "Привет, { NUMBER($name) }"),
        )
        .unwrap();
    });
    let status = assert_json_ok(&run(&broken, &["i18n", "status"]), ExitCode::Ok);
    assert_eq!(status["locales"][1]["locale"], "ru");
    assert_eq!(status["locales"][1]["coverage"], 66);
    assert_eq!(status["problems"][0]["id"], "greeting");
    assert!(
        status["problems"][0]["file"]
            .as_str()
            .unwrap()
            .ends_with("ru/probe.ftl")
    );
}
