//! `rachi wallpaper maint publish` against a GitHub that has no releases and a fake `gh` on the `PATH`.
//! No real `gh`, no network, no keyring.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::server::{Reply, Server};
use common::{add_previews, catalog, clone_of_fixture};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};

const FAKE_TOKEN: &str = "test-token-not-real";

/// A GitHub with no release at all.
fn empty_github() -> Server {
    Server::start(Box::new(|_| Reply::status("404 Not Found")))
}

/// A `gh` that writes every call, and the token it was given, to `calls.log` next to it.
fn fake_gh(folder: &Path) -> PathBuf {
    let program = folder.join("gh");
    let log = folder.join("calls.log");
    fs::write(
        &program,
        format!(
            "#!/bin/sh\necho \"$* token=$GH_TOKEN\" >> {}\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    log
}

fn quick_throttle(clone: &Path) {
    fs::write(
        clone.join("wall.toml"),
        "[throttle]\ndefault = 0.0\njitter = 0.0\n\n[throttle.hosts]\ngh-upload = 0.0\n",
    )
    .unwrap();
}

fn publish(
    clone: &Path,
    github: &str,
    gh_folder: &Path,
    token: bool,
    arguments: &[&str],
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
    command
        .args(["wallpaper", "maint", "publish"])
        .args(arguments)
        .arg("--clone")
        .arg(clone)
        .arg("--json")
        .env("RACHI_GITHUB_API", github)
        .env("PATH", gh_folder)
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN");
    if token {
        command.env("GH_TOKEN", FAKE_TOKEN);
    }
    command.output().expect("rachi starts")
}

fn prepared() -> (
    tempfile::TempDir,
    PathBuf,
    tempfile::TempDir,
    PathBuf,
    Server,
) {
    let (guard, clone) = clone_of_fixture();
    add_previews(&clone);
    quick_throttle(&clone);
    let gh_folder = tempfile::tempdir().unwrap();
    let log = fake_gh(gh_folder.path());
    (guard, clone, gh_folder, log, empty_github())
}

#[test]
fn publish_dry_run_no_writes() {
    let (_guard, clone, gh_folder, log, github) = prepared();
    let output = publish(
        &clone,
        &github.url(""),
        gh_folder.path(),
        false,
        &["--dry-run"],
    );
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["dry_run"], true);
    assert!(!document["upload"].as_array().unwrap().is_empty());
    assert!(
        !document["releases_to_create"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!log.exists(), "gh was run");
}

#[test]
fn publish_without_a_token_is_auth_required_before_any_write() {
    let (_guard, clone, gh_folder, log, github) = prepared();
    let output = publish(&clone, &github.url(""), gh_folder.path(), false, &[]);
    assert_json_error(&output, &catalog(), "auth.required");
    assert_eq!(output.status.code(), Some(3));
    assert!(!log.exists(), "gh was run");
}

#[test]
fn publish_creates_releases_and_uploads_through_gh_and_hides_the_token() {
    let (_guard, clone, gh_folder, log, github) = prepared();
    let output = publish(&clone, &github.url(""), gh_folder.path(), true, &[]);
    let document = assert_json_ok(&output, ExitCode::Ok);
    let calls = fs::read_to_string(log).unwrap();
    let created = document["releases_to_create"].as_array().unwrap().len();
    let uploaded = document["upload"].as_array().unwrap().len();
    assert_eq!(
        calls
            .lines()
            .filter(|line| line.starts_with("release create"))
            .count(),
        created
    );
    assert_eq!(
        calls
            .lines()
            .filter(|line| line.starts_with("release upload"))
            .count(),
        uploaded
    );
    assert!(calls.contains("--latest=false"));
    assert!(
        calls
            .lines()
            .all(|line| line.ends_with(&format!("token={FAKE_TOKEN}")))
    );
    let text = Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "maint", "publish", "--dry-run", "--clone"])
        .arg(&clone)
        .env("RACHI_GITHUB_API", github.url(""))
        .env("GH_TOKEN", FAKE_TOKEN)
        .output()
        .unwrap();
    for shown in [&output.stdout, &output.stderr, &text.stdout, &text.stderr] {
        assert!(!String::from_utf8_lossy(shown).contains(FAKE_TOKEN));
    }
}
