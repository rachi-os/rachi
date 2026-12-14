//! `rachi wallpaper repo new --blank` on a sandbox home with a fake `gh` on the `PATH`. No real `gh`, no
//! network, no keyring.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use tempfile::TempDir;

mod common;
use common::catalog;

const FAKE_TOKEN: &str = "test-token-not-real";
const REPOS_FILE: &str = ".config/rachi/wallpapers/repos.toml";

struct Machine {
    directory: TempDir,
}

impl Machine {
    fn new() -> Self {
        let machine = Self {
            directory: TempDir::new().expect("a sandbox"),
        };
        fs::create_dir_all(machine.home()).expect("a home");
        fs::create_dir_all(machine.programs()).expect("a folder of programs");
        let program = machine.programs().join("gh");
        fs::write(
            &program,
            format!(
                "#!/bin/sh\nif [ \"$1\" = auth ]; then exit 1; fi\necho \"$* token=$GH_TOKEN\" >> {}\n",
                machine.log().display()
            ),
        )
        .expect("a fake gh");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("executable");
        machine
    }

    fn home(&self) -> PathBuf {
        self.directory.path().join("home")
    }

    fn programs(&self) -> PathBuf {
        self.directory.path().join("programs")
    }

    fn log(&self) -> PathBuf {
        self.directory.path().join("calls.log")
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.log())
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn user_repos(&self) -> String {
        fs::read_to_string(self.home().join(REPOS_FILE)).unwrap_or_default()
    }

    fn new_repo(&self, arguments: &[&str], token: bool) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        command
            .args(["wallpaper", "repo", "new"])
            .args(arguments)
            .args(["--json", "--root"])
            .arg(self.directory.path().join("system"))
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", self.programs())
            .env("RACHI_NO_KEYRING", "1");
        if token {
            command.env("GH_TOKEN", FAKE_TOKEN);
        }
        command.output().expect("rachi starts")
    }
}

/// The text a call of `gh api` pushed to `path`, decoded.
fn pushed(calls: &[String], path: &str) -> String {
    let suffix = format!("contents/{path} ");
    let call = calls
        .iter()
        .find(|call| call.contains(&suffix))
        .unwrap_or_else(|| panic!("no push of {path} in {calls:?}"));
    let encoded = call
        .split_whitespace()
        .find_map(|word| word.strip_prefix("content="))
        .expect("a content field");
    String::from_utf8(STANDARD.decode(encoded).expect("base64")).expect("text")
}

#[test]
fn wallpaper_repo_new_blank() {
    let machine = Machine::new();
    let output = machine.new_repo(&["ann/walls", "--blank"], true);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["repository"], "ann/walls");
    assert_eq!(document["added"], true);
    let calls = machine.calls();
    assert!(
        calls[0].starts_with("repo create ann/walls --public"),
        "{calls:?}"
    );
    assert!(
        calls
            .iter()
            .all(|call| call.ends_with(&format!("token={FAKE_TOKEN}")))
    );
    assert!(
        calls.iter().all(|call| !call.contains("release")),
        "no release: {calls:?}"
    );
    assert_eq!(calls.len(), 5, "{calls:?}");
    assert!(!pushed(&calls, "sources.toml").contains("[[image]]"));
    let wall = pushed(&calls, "wall.toml");
    assert!(wall.contains("repo = \"ann/walls\""));
    assert_eq!(wall.matches("[[store]]").count(), 1);
    assert!(pushed(&calls, "README.md").contains("rachi wallpaper repo add ann/walls"));
    let workflow = pushed(&calls, ".github/workflows/ci.yml");
    assert!(workflow.contains("rachi wallpaper repo verify --clone ."));
    assert!(!workflow.contains("python"));
    let followed = machine.user_repos();
    assert!(followed.contains("id = \"walls\"") && followed.contains("url = \"ann/walls\""));
    assert!(!followed.contains("private"));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(!text.contains(FAKE_TOKEN));
}

#[test]
fn wallpaper_repo_new_private_creates_a_private_repository() {
    let machine = Machine::new();
    let output = machine.new_repo(&["ann/walls", "--blank", "--private"], true);
    assert_json_ok(&output, ExitCode::Ok);
    assert!(machine.calls()[0].starts_with("repo create ann/walls --private"));
    assert!(machine.user_repos().contains("kind = \"private\""));
    assert!(pushed(&machine.calls(), "wall.toml").contains("visibility = \"private\""));
}

#[test]
fn wallpaper_repo_new_without_blank_is_input_invalid() {
    let machine = Machine::new();
    let output = machine.new_repo(&["ann/walls"], true);
    assert_json_error(&output, &catalog(), "input.invalid");
    assert_eq!(output.status.code(), Some(2));
    assert!(machine.calls().is_empty());
}

#[test]
fn wallpaper_repo_new_dry_run_writes_nothing() {
    let machine = Machine::new();
    let output = machine.new_repo(&["ann/walls", "--blank", "--dry-run"], false);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["dry_run"], true);
    assert_eq!(document["added"], false);
    let operations = document["operations"].as_array().expect("a list");
    assert_eq!(operations.len(), 5);
    assert!(machine.calls().is_empty(), "gh was run");
    assert!(machine.user_repos().is_empty());
}

#[test]
fn wallpaper_repo_new_without_a_token_is_auth_required_before_any_write() {
    let machine = Machine::new();
    let output = machine.new_repo(&["ann/walls", "--blank"], false);
    assert_json_error(&output, &catalog(), "auth.required");
    assert_eq!(output.status.code(), Some(3));
    assert!(machine.calls().is_empty());
    assert!(machine.user_repos().is_empty());
}

#[test]
fn wallpaper_repo_new_refuses_an_id_that_follows_another_repository_before_creating() {
    let machine = Machine::new();
    let first = machine.new_repo(&["ann/walls", "--blank"], true);
    assert_json_ok(&first, ExitCode::Ok);
    let before = machine.calls().len();
    let second = machine.new_repo(&["bob/walls", "--blank"], true);
    assert_json_error(&second, &catalog(), "input.invalid");
    assert_eq!(machine.calls().len(), before);
}
