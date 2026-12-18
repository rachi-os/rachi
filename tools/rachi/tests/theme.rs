//! `rachi theme build|show` and `rachi schema theme` on the real `design/tokens`, in a sandbox: the base goes
//! where `--out` says and nothing reaches the user's configuration.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Sandbox, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::Value;

fn tokens() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/tokens")
}

fn build(sandbox: &Sandbox, tokens: &Path, more: &[&str]) -> std::process::Output {
    let tokens = tokens.display().to_string();
    let mut arguments = vec!["theme", "build", "--tokens", tokens.as_str()];
    arguments.extend_from_slice(more);
    sandbox.rachi(&arguments)
}

fn ship_base(sandbox: &Sandbox) -> PathBuf {
    let theme_dir = sandbox.root().join("usr/share/rachi/theme");
    let out = theme_dir.display().to_string();
    assert_json_ok(&build(sandbox, &tokens(), &["--out", &out]), ExitCode::Ok);
    theme_dir
}

fn broken_tokens(file: &str, from: &str, to: &str) -> tempfile::TempDir {
    let copy = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(tokens()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), copy.path().join(entry.file_name())).unwrap();
    }
    let text = fs::read_to_string(copy.path().join(file)).unwrap_or_default();
    assert!(
        from.is_empty() || text.contains(from),
        "{file} no longer holds {from}"
    );
    let changed = if from.is_empty() {
        to.to_owned()
    } else {
        text.replacen(from, to, 1)
    };
    fs::write(copy.path().join(file), changed).unwrap();
    copy
}

#[test]
fn schema_theme() {
    let sandbox = Sandbox::new();
    let document: Value = assert_json_ok(&sandbox.rachi(&["schema", "theme"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_theme", document);
}

#[test]
fn build_without_out_checks_and_writes_nothing() {
    let sandbox = Sandbox::new();
    let built = assert_json_ok(&build(&sandbox, &tokens(), &[]), ExitCode::Ok);
    assert_eq!(built["contract"], 1);
    assert_eq!(built["themes"][0]["scheme"], "dark");
    assert_eq!(built["themes"][1]["file"], Value::Null);
    assert!(
        !sandbox.home().exists(),
        "theme build made {}",
        sandbox.home().display()
    );
}

#[test]
fn build_writes_both_schemes_under_out_and_only_there() {
    let sandbox = Sandbox::new();
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("theme").display().to_string();
    let planned = assert_json_ok(
        &build(&sandbox, &tokens(), &["--out", &target, "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(planned["dry_run"], true);
    assert_eq!(planned["themes"][0]["changed"], true);
    assert!(!out.path().join("theme").exists(), "--dry-run wrote");

    let built = assert_json_ok(
        &build(&sandbox, &tokens(), &["--out", &target]),
        ExitCode::Ok,
    );
    assert_eq!(built["themes"][1]["changed"], true);
    let names: Vec<String> = fs::read_dir(out.path().join("theme"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(names, ["Theme-dark.json", "Theme-light.json"]);
    let light: Value = serde_json::from_str(
        &fs::read_to_string(out.path().join("theme/Theme-light.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(light["ui"]["scheme"], "light");
    assert_eq!(light["component"]["barPanel"]["height"]["m"], 32);
    insta::assert_json_snapshot!("theme_base_light", light);

    let again = assert_json_ok(
        &build(&sandbox, &tokens(), &["--out", &target]),
        ExitCode::Ok,
    );
    assert_eq!(again["themes"][0]["changed"], false);
    assert!(
        !sandbox.home().exists(),
        "theme build made {}",
        sandbox.home().display()
    );
}

#[test]
fn build_refuses_to_write_into_the_users_configuration() {
    let sandbox = Sandbox::new();
    let profile = sandbox
        .home()
        .join(".config/rachi/shell")
        .display()
        .to_string();
    let envelope = assert_json_error(
        &build(&sandbox, &tokens(), &["--out", &profile]),
        &catalog(),
        "input.invalid",
    );
    assert_eq!(envelope.error.details["argument"], "--out");
    assert!(!sandbox.home().exists());
}

#[test]
fn build_names_the_key_of_broken_tokens() {
    let sandbox = Sandbox::new();
    let cases = [
        (
            "theme-dark.json",
            "{color.neutral.50}",
            "{color.neutral.55}",
            "role.bg.base",
        ),
        (
            "theme-dark.json",
            r#""base": { "$value": "{color.neutral.50}""#,
            r#""base": { "$value": "{role.bg.base}""#,
            "role.bg.base",
        ),
        (
            "space.json",
            r#""m": { "$value": "8px" }"#,
            r#""m": { "$value": "8em" }"#,
            "space.m",
        ),
        (
            "effects.json",
            r#""bar": { "$value": 0.9"#,
            r#""bar": { "$value": 9"#,
            "effects.opacity.bar",
        ),
        (
            "flat.json",
            "",
            r##"{"color.bg.base": "#000000"}"##,
            "color.bg.base",
        ),
    ];
    for (file, from, to, key) in cases {
        let broken = broken_tokens(file, from, to);
        let envelope = assert_json_error(
            &build(&sandbox, broken.path(), &[]),
            &catalog(),
            "input.invalid",
        );
        assert_eq!(
            envelope.error.details["argument"], key,
            "{}",
            envelope.error.message
        );
        assert!(envelope.error.message.contains(key));
    }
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

/// M9 T83: nothing asks again from time to time. While the user's theme is absent the answer names the first
/// path on the way to it that does not exist, so its appearing is seen by a watch.
#[test]
fn show_names_where_the_users_theme_will_appear() {
    let sandbox = Sandbox::new();
    let theme_dir = ship_base(&sandbox);
    let applied = sandbox.home().join(".config/rachi/shell/Theme.json");
    fs::create_dir_all(sandbox.home()).unwrap();
    let base = assert_json_ok(&sandbox.rachi(&["theme", "show"]), ExitCode::Ok);
    assert_eq!(
        watch_of(&base),
        [
            theme_dir.join("Theme-dark.json"),
            sandbox.home().join(".config")
        ]
    );

    let nearer = sandbox.home().join(".config/rachi");
    fs::create_dir_all(&nearer).unwrap();
    let base = assert_json_ok(&sandbox.rachi(&["theme", "show"]), ExitCode::Ok);
    assert_eq!(
        watch_of(&base),
        [
            theme_dir.join("Theme-dark.json"),
            nearer.join("shell"),
            nearer.join("ui.toml")
        ]
    );

    sandbox.put_in_home(
        ".config/rachi/shell/Theme.json",
        &fs::read_to_string(theme_dir.join("Theme-light.json")).unwrap(),
    );
    let user = assert_json_ok(&sandbox.rachi(&["theme", "show"]), ExitCode::Ok);
    // The settings of the look are not made yet: they are watched for by their own path.
    assert_eq!(watch_of(&user), [applied, nearer.join("ui.toml")]);
}

#[test]
fn show_gives_the_base_until_a_theme_is_applied_then_the_users() {
    let sandbox = Sandbox::new();
    let theme_dir = ship_base(&sandbox);
    let base = assert_json_ok(&sandbox.rachi(&["theme", "show"]), ExitCode::Ok);
    assert_eq!(base["layer"], "base");
    assert_eq!(base["pending"], true);
    assert_eq!(base["theme"]["ui.scheme"], "dark");
    assert_eq!(base["theme"]["color.bg.base"], "#0B0D10");
    assert_eq!(base["theme"]["effects.elevation"]["2"]["blur"], 8);
    assert_eq!(base["theme"]["ui.motion"], "normal");
    assert!(["full", "reduced", "none"].contains(&base["theme"]["ui.effects"].as_str().unwrap()));
    assert_eq!(
        base["watch"][0],
        theme_dir.join("Theme-dark.json").display().to_string()
    );

    let light = fs::read_to_string(theme_dir.join("Theme-light.json")).unwrap();
    sandbox.put_in_home(".config/rachi/shell/Theme.json", &light);
    let applied = assert_json_ok(&sandbox.rachi(&["theme", "show"]), ExitCode::Ok);
    assert_eq!(applied["layer"], "user");
    assert_eq!(applied["pending"], false);
    assert_eq!(applied["theme"]["ui.scheme"], "light");
}

#[test]
fn show_refuses_a_theme_without_a_key_and_names_it() {
    let sandbox = Sandbox::new();
    let theme_dir = ship_base(&sandbox);
    let dark = fs::read_to_string(theme_dir.join("Theme-dark.json")).unwrap();
    let mut theme: Value = serde_json::from_str(&dark).unwrap();
    theme["component"]["barPanel"]["height"]
        .as_object_mut()
        .unwrap()
        .remove("m");
    sandbox.put_in_home(".config/rachi/shell/Theme.json", &theme.to_string());
    let envelope = assert_json_error(
        &sandbox.rachi(&["theme", "show"]),
        &catalog(),
        "input.invalid",
    );
    assert_eq!(
        envelope.error.details["argument"],
        "component.barPanel.height.m"
    );

    theme["component"]["barPanel"]["height"]["m"] = Value::from("32px");
    sandbox.put_in_home(".config/rachi/shell/Theme.json", &theme.to_string());
    let envelope = assert_json_error(
        &sandbox.rachi(&["theme", "show"]),
        &catalog(),
        "input.invalid",
    );
    assert!(
        envelope.error.message.contains("wrong type"),
        "{}",
        envelope.error.message
    );
}

#[test]
fn show_without_any_theme_is_an_error() {
    let sandbox = Sandbox::new();
    let envelope = assert_json_error(
        &sandbox.rachi(&["theme", "show"]),
        &catalog(),
        "input.invalid",
    );
    assert!(envelope.error.message.contains("Theme-dark.json"));
}
