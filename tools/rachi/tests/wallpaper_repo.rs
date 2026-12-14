//! `rachi wallpaper repo list` on a sandbox home and system root: no network, no keyring, no `gh`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use common::catalog;
use common::server::{Reply, Server};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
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

    fn user_repos_text(&self) -> String {
        fs::read_to_string(self.home().join(".config/rachi/wallpapers/repos.toml"))
            .unwrap_or_default()
    }

    /// `rachi wallpaper repo <arguments>` with the GitHub API at `api` (a local address) and no real tools.
    fn repo(&self, arguments: &[&str], api: &str, token: Option<&str>) -> Output {
        let empty_path = self.directory.path().join("no-programs");
        fs::create_dir_all(&empty_path).expect("an empty folder");
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        command
            .args(["wallpaper", "repo"])
            .args(arguments)
            .args(["--json", "--root"])
            .arg(self.system())
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", &empty_path)
            .env("RACHI_GITHUB_API", api)
            .env("RACHI_NO_KEYRING", "1");
        if let Some(value) = token {
            command.env("GH_TOKEN", value);
        }
        command.output().expect("rachi starts")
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

/// A GitHub with one repository, `ann/walls`, whose latest set release carries `catalog` (none: no asset).
fn github_with(catalog: Option<&'static str>) -> Server {
    let own_address = Arc::new(Mutex::new(String::new()));
    let seen = own_address.clone();
    let server = Server::start(Box::new(move |line| match line {
        "GET /repos/ann/walls/releases?per_page=100&page=1" => {
            Reply::ok(r#"[{"tag_name":"set-2026.10"},{"tag_name":"set-2026.12"}]"#)
        }
        "GET /repos/ann/walls/releases/tags/set-2026.12" => Reply::ok(r#"{"id":9}"#),
        "GET /repos/ann/walls/releases/9/assets?per_page=100&page=1" => {
            let address = seen.lock().expect("address").clone();
            let rows = catalog.map_or_else(String::new, |_| {
                format!(r#"{{"name":"catalog.json","browser_download_url":"{address}/files/catalog.json"}}"#)
            });
            Reply::ok(format!("[{rows}]"))
        }
        "GET /files/catalog.json" => Reply::ok(catalog.unwrap_or("{}")),
        _ => Reply::status("404 Not Found"),
    }));
    *own_address.lock().expect("address") = server.url("");
    server
}

const GOOD_CATALOG: &str = r#"{"images":[{"id":"city-001","sha256":"aa"}]}"#;

fn user_repos_path(machine: &Machine) -> PathBuf {
    machine.home().join(".config/rachi/wallpapers/repos.toml")
}

#[test]
fn wallpaper_repo_add_valid() {
    let machine = Machine::new();
    machine.user_repos("# my own notes\n[[repo]]\nid = \"public\"\nmirror = \"ann/mirror\"\n");
    let github = github_with(Some(GOOD_CATALOG));
    let api = github.url("");

    let dry = machine.repo(&["add", "ann/walls", "--dry-run"], &api, None);
    assert_eq!(assert_json_ok(&dry, ExitCode::Ok)["added"], false);
    assert!(!machine.user_repos_text().contains("walls"));

    let output = machine.repo(
        &["add", "https://github.com/ann/walls.git", "--id", "mine"],
        &api,
        None,
    );
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["id"], "mine");
    assert_eq!(document["url"], "ann/walls");
    assert_eq!(document["added"], true);
    let written = machine.user_repos_text();
    assert!(written.starts_with("# my own notes\n"), "{written}");
    assert!(written.contains("id = \"mine\"") && written.contains("url = \"ann/walls\""));

    let again = machine.repo(&["add", "ann/walls"], &api, None);
    assert_eq!(assert_json_ok(&again, ExitCode::Ok)["added"], false);
    assert_eq!(machine.user_repos_text(), written);
    let listed = rows(&machine.list(None));
    assert_eq!(listed[1]["id"], "mine");
}

#[test]
fn wallpaper_repo_add_bad_layout() {
    for served in [
        Some(r#"{"sets":[1]}"#),
        Some(r#"{"images":[{"id":"a"}]}"#),
        None,
    ] {
        let machine = Machine::new();
        let github = github_with(served);
        let output = machine.repo(&["add", "ann/walls"], &github.url(""), None);
        assert_json_error(&output, &catalog(), "input.invalid");
        assert!(!user_repos_path(&machine).exists());
    }
    let machine = Machine::new();
    let output = machine.repo(&["add", "not a repository"], "http://127.0.0.1:1", None);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn wallpaper_repo_add_private_needs_token() {
    let machine = Machine::new();
    let github = github_with(Some(GOOD_CATALOG));
    let api = github.url("");

    let refused = machine.repo(&["add", "ann/walls", "--private"], &api, None);
    assert_json_error(&refused, &catalog(), "auth.required");
    assert!(!user_repos_path(&machine).exists());
    assert!(
        github.request_lines().is_empty(),
        "the network was read before the guard"
    );

    let dry = machine.repo(&["add", "ann/walls", "--private", "--dry-run"], &api, None);
    assert_eq!(dry.status.code(), Some(0));
    assert!(!user_repos_path(&machine).exists());

    let accepted = machine.repo(&["add", "ann/walls", "--private"], &api, Some(FAKE_TOKEN));
    assert_eq!(assert_json_ok(&accepted, ExitCode::Ok)["kind"], "private");
    assert!(machine.user_repos_text().contains("kind = \"private\""));
    let printed = format!(
        "{}{}{}",
        String::from_utf8_lossy(&accepted.stdout),
        String::from_utf8_lossy(&accepted.stderr),
        machine.user_repos_text()
    );
    assert!(!printed.contains(FAKE_TOKEN));
}

fn put_store(machine: &Machine, repo: &str, hashes: &[&str]) {
    let data = machine.home().join(".local/share/rachi/wallpapers");
    let images: Vec<String> = hashes
        .iter()
        .map(|hash| format!(r#"{{"sha256":"{hash}"}}"#))
        .collect();
    machine.put(
        &data.join(format!("repos/{repo}/sets/set-2026.12.json")),
        &format!(r#"{{"images":[{}]}}"#, images.join(",")),
    );
}

fn object(machine: &Machine, hash: &str) -> PathBuf {
    machine
        .home()
        .join(format!(".local/share/rachi/wallpapers/objects/{hash}.jpg"))
}

#[test]
fn wallpaper_repo_remove_keeps_objects() {
    let machine = Machine::new();
    machine.user_repos("# notes\n[[repo]]\nid = \"mine\"\nurl = \"ann/walls\"\n");
    put_store(&machine, "public", &["aa", "bb"]);
    put_store(&machine, "mine", &["bb", "cc"]);
    for hash in ["aa", "bb", "cc"] {
        machine.put(&object(&machine, hash), "x");
    }
    let api = "http://127.0.0.1:1";

    let public = machine.repo(&["remove", "public"], api, None);
    assert_eq!(assert_json_ok(&public, ExitCode::Ok)["action"], "disabled");
    let written = machine.user_repos_text();
    assert!(
        written.starts_with("# notes\n") && written.contains("enabled = false"),
        "{written}"
    );
    assert!(rows(&machine.list(None))[0]["enabled"] == false);
    let again = machine.repo(&["remove", "public"], api, None);
    assert_eq!(assert_json_ok(&again, ExitCode::Ok)["action"], "unchanged");

    let dry = machine.repo(&["remove", "mine", "--purge", "--dry-run"], api, None);
    let document = assert_json_ok(&dry, ExitCode::Ok);
    assert_eq!(document["purged"], serde_json::json!(["cc"]));
    assert_eq!(machine.user_repos_text(), written);
    assert!(object(&machine, "cc").exists());

    let plain = machine.repo(&["remove", "mine"], api, None);
    assert_eq!(assert_json_ok(&plain, ExitCode::Ok)["action"], "removed");
    assert!(!machine.user_repos_text().contains("walls"));
    for hash in ["aa", "bb", "cc"] {
        assert!(
            object(&machine, hash).exists(),
            "{hash} was deleted without --purge"
        );
    }

    machine.user_repos(&format!(
        "{}[[repo]]\nid = \"mine\"\nurl = \"ann/walls\"\n",
        machine.user_repos_text()
    ));
    let purged = machine.repo(&["remove", "mine", "--purge"], api, None);
    assert_eq!(
        assert_json_ok(&purged, ExitCode::Ok)["purged"],
        serde_json::json!(["cc"])
    );
    assert!(!object(&machine, "cc").exists());
    assert!(object(&machine, "bb").exists() && object(&machine, "aa").exists());

    let unknown = machine.repo(&["remove", "ghost"], api, None);
    assert_eq!(unknown.status.code(), Some(2));
}
