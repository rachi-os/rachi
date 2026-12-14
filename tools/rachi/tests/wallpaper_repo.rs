//! `rachi wallpaper repo list` on a sandbox home and system root: no network, no keyring, no `gh`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use serde_json::Value;
use tempfile::TempDir;

const FAKE_TOKEN: &str = "test-token-not-real";

struct Machine {
    directory: TempDir,
}

impl Machine {
    fn new() -> Self {
        Self {
            directory: TempDir::new().expect("a sandbox"),
        }
    }

    fn home(&self) -> PathBuf {
        self.directory.path().join("home")
    }

    fn system(&self) -> PathBuf {
        self.directory.path().join("system")
    }

    fn put(&self, file: &Path, content: &str) {
        fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        fs::write(file, content).expect("a file");
    }

    fn user_repos(&self, content: &str) {
        self.put(
            &self.home().join(".config/rachi/wallpapers/repos.toml"),
            content,
        );
    }

    fn list(&self, token: Option<&str>) -> Output {
        let empty_path = self.directory.path().join("no-programs");
        fs::create_dir_all(&empty_path).expect("an empty folder");
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        command
            .args(["wallpaper", "repo", "list", "--json", "--root"])
            .arg(self.system())
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", &empty_path)
            .env("RACHI_NO_KEYRING", "1");
        if let Some(value) = token {
            command.env("GH_TOKEN", value);
        }
        command.output().expect("rachi starts")
    }
}

fn rows(output: &Output) -> Vec<Value> {
    let document = assert_json_ok(output, ExitCode::Ok);
    document["repos"].as_array().expect("repos").clone()
}

#[test]
fn wallpaper_repo_list_default_only() {
    let machine = Machine::new();
    let found = rows(&machine.list(None));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["id"], "public");
    assert_eq!(found[0]["url"], "rachi-os/rachi-wallpapers");
    assert_eq!(found[0]["kind"], "public");
    assert_eq!(found[0]["enabled"], true);
    assert_eq!(found[0]["sets"], 0);
    assert_eq!(found[0]["auth"], "n/a");
}

#[test]
fn the_package_file_replaces_the_built_in_entry_and_the_user_merges_over_it() {
    let machine = Machine::new();
    machine.put(
        &machine
            .system()
            .join("usr/share/rachi/wallpapers/repos.toml"),
        "[[repo]]\nid = \"public\"\nurl = \"rachi-os/packaged\"\n",
    );
    machine.user_repos(
        "[[repo]]\nid = \"public\"\nenabled = false\n\n[[repo]]\nid = \"mine\"\nurl = \"ann/walls\"\n",
    );
    let found = rows(&machine.list(None));
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["url"], "rachi-os/packaged");
    assert_eq!(found[0]["enabled"], false);
    assert_eq!(found[1]["id"], "mine");
}

#[test]
fn list_counts_what_is_in_the_local_store() {
    let machine = Machine::new();
    let data = machine.home().join(".local/share/rachi/wallpapers");
    machine.put(
        &data.join("repos/public/sets/set-2026.12.json"),
        r#"{"images":[{"sha256":"aa"},{"sha256":"bb"}]}"#,
    );
    machine.put(&data.join("objects/aa.jpg"), "x");
    let found = rows(&machine.list(None));
    assert_eq!(found[0]["sets"], 1);
    assert_eq!(found[0]["images"], 2);
    assert_eq!(found[0]["downloaded"], 1);
    assert_eq!(found[0]["downloaded_share"], 0.5);
}

#[test]
fn list_shows_auth_flag_not_token() {
    let machine = Machine::new();
    machine.user_repos("[[repo]]\nid = \"mine\"\nurl = \"ann/walls\"\nkind = \"private\"\n");

    let without = machine.list(None);
    assert_eq!(rows(&without)[1]["auth"], "missing");

    let with = machine.list(Some(FAKE_TOKEN));
    assert_eq!(rows(&with)[1]["auth"], "ok");
    for output in [&without, &with] {
        let printed = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!printed.contains(FAKE_TOKEN));
    }
}

#[test]
fn a_broken_repos_file_is_input_invalid() {
    let machine = Machine::new();
    machine.user_repos("[[repo]]\nid = \"mine\"\n");
    let output = machine.list(None);
    assert_eq!(output.status.code(), Some(2));
}
