//! `rachi wallpaper repo copy` on a sandbox home: a local fake GitHub answers the reads, a fake `gh` on the
//! `PATH` takes the writes. No real `gh`, network or keyring.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use common::catalog;
use common::server::{Reply, Server};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use tempfile::TempDir;

const FAKE_TOKEN: &str = "test-token-not-real";
const SOURCE: &str = "rachi-os/rachi-wallpapers";
const FORK: &str = "ann/walls";
const REPOS_FILE: &str = ".config/rachi/wallpapers/repos.toml";

struct Picture {
    bytes: Vec<u8>,
    sha256: String,
}

impl Picture {
    fn new(text: &str) -> Self {
        let directory = TempDir::new().expect("a folder");
        let file = directory.path().join("picture");
        fs::write(&file, text).expect("a file");
        Self {
            bytes: text.as_bytes().to_vec(),
            sha256: rachi_wallpaper::sha256_file(&file).expect("a hash"),
        }
    }

    fn original(&self) -> String {
        format!("{}.jpg", self.sha256)
    }

    fn preview(&self) -> String {
        format!("{}.screen.webp", self.sha256)
    }

    fn release(&self) -> String {
        format!("objects-{}", &self.sha256[..1])
    }
}

struct Release {
    slug: &'static str,
    tag: String,
    assets: Vec<(String, Vec<u8>)>,
}

fn set_release(slug: &'static str, tag: &str, pictures: &[&Picture]) -> Release {
    let images: Vec<String> = pictures
        .iter()
        .map(|picture| format!(r#"{{"id":"p-{0}","sha256":"{0}"}}"#, picture.sha256))
        .collect();
    Release {
        slug,
        tag: tag.to_owned(),
        assets: vec![(
            "catalog.json".to_owned(),
            format!(r#"{{"images":[{}]}}"#, images.join(",")).into_bytes(),
        )],
    }
}

fn object_release(slug: &'static str, pictures: &[&Picture]) -> Release {
    Release {
        slug,
        tag: pictures[0].release(),
        assets: pictures
            .iter()
            .flat_map(|picture| {
                [
                    (picture.original(), picture.bytes.clone()),
                    (picture.preview(), b"preview".to_vec()),
                ]
            })
            .collect(),
    }
}

fn file_path(release: &Release, name: &str) -> String {
    format!("/files/{}/{}/{name}", release.slug, release.tag)
}

fn fake_github(releases: Vec<Release>) -> Server {
    let address = Arc::new(Mutex::new(String::new()));
    let own = address.clone();
    let server = Server::start(Box::new(move |line| answer(&releases, &own, line)));
    *address.lock().expect("address") = server.url("");
    server
}

fn answer(releases: &[Release], address: &Mutex<String>, line: &str) -> Reply {
    let address = address.lock().expect("address").clone();
    let Some(path) = line.strip_prefix("GET ") else {
        return Reply::status("404 Not Found");
    };
    for (index, release) in releases.iter().enumerate() {
        let base = format!("/repos/{}", release.slug);
        let id = index + 1;
        if path == format!("{base}/releases?per_page=100&page=1") {
            let tags: Vec<String> = releases
                .iter()
                .filter(|other| other.slug == release.slug)
                .map(|other| format!(r#"{{"tag_name":"{}"}}"#, other.tag))
                .collect();
            return Reply::ok(format!("[{}]", tags.join(",")));
        }
        if path == format!("{base}/releases/tags/{}", release.tag) {
            return Reply::ok(format!(r#"{{"id":{id}}}"#));
        }
        if path == format!("{base}/releases/{id}/assets?per_page=100&page=1") {
            let rows: Vec<String> = release
                .assets
                .iter()
                .map(|(name, bytes)| {
                    let url = format!("{address}{}", file_path(release, name));
                    format!(
                        r#"{{"name":"{name}","size":{},"browser_download_url":"{url}"}}"#,
                        bytes.len()
                    )
                })
                .collect();
            return Reply::ok(format!("[{}]", rows.join(",")));
        }
        for (name, bytes) in &release.assets {
            if path == file_path(release, name) {
                return Reply::ok(bytes.clone()).header("Content-Type", "image/jpeg");
            }
        }
    }
    Reply::status("404 Not Found")
}

struct Machine {
    directory: TempDir,
}

impl Machine {
    fn new() -> Self {
        let machine = Self {
            directory: TempDir::new().expect("a sandbox"),
        };
        fs::create_dir_all(machine.home()).expect("a home");
        fs::create_dir_all(machine.programs()).expect("programs");
        fs::create_dir_all(machine.uploads()).expect("uploads");
        let program = machine.programs().join("gh");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = auth ]; then exit 1; fi\n\
             if [ \"$1\" = api ] && [ \"$2\" = user ]; then echo ann; exit 0; fi\n\
             echo \"$* token=$GH_TOKEN\" >> {log}\n\
             if [ \"$1\" = release ] && [ \"$2\" = upload ]; then /usr/bin/cp \"$4\" \"{uploads}/$3__${{4##*/}}\"; fi\n",
            log = machine.log().display(),
            uploads = machine.uploads().display(),
        );
        fs::write(&program, script).expect("a fake gh");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("executable");
        machine
    }

    fn home(&self) -> PathBuf {
        self.directory.path().join("home")
    }

    fn programs(&self) -> PathBuf {
        self.directory.path().join("programs")
    }

    fn uploads(&self) -> PathBuf {
        self.directory.path().join("uploads")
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

    fn uploaded(&self, release: &str, name: &str) -> Option<Vec<u8>> {
        fs::read(self.uploads().join(format!("{release}__{name}"))).ok()
    }

    fn user_repos(&self) -> String {
        fs::read_to_string(self.home().join(REPOS_FILE)).unwrap_or_default()
    }

    fn put_user_repos(&self, content: &str) {
        let file = self.home().join(REPOS_FILE);
        fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        fs::write(file, content).expect("a file");
    }

    fn copy(&self, arguments: &[&str], server: &Server, token: bool) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        command
            .args(["wallpaper", "repo", "copy"])
            .args(arguments)
            .args(["--json", "--root"])
            .arg(self.directory.path().join("system"))
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", self.programs())
            .env("RACHI_GITHUB_API", server.url(""))
            .env("RACHI_NO_KEYRING", "1");
        if token {
            command.env("GH_TOKEN", FAKE_TOKEN);
        }
        command.output().expect("rachi starts")
    }
}

#[test]
fn wallpaper_repo_copy_plan() {
    let (first, second) = (
        Picture::new("first picture"),
        Picture::new("second picture"),
    );
    assert_ne!(first.release(), second.release());
    let server = fake_github(vec![
        set_release(SOURCE, "set-2026.12", &[&first, &second]),
        object_release(SOURCE, &[&first]),
        object_release(SOURCE, &[&second]),
    ]);
    let machine = Machine::new();
    let output = machine.copy(&["public", "--as", FORK, "--dry-run"], &server, false);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["dry_run"], true);
    assert_eq!(document["added"], false);
    assert_eq!(document["repository"], FORK);
    assert_eq!(document["sets"][0], "set-2026.12");
    let operations: Vec<&str> = document["operations"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|line| line.as_str())
        .collect();
    assert!(
        operations[0].starts_with(&format!("gh repo fork {SOURCE}")),
        "{operations:?}"
    );
    for picture in [&first, &second] {
        let release = picture.release();
        assert!(
            operations
                .iter()
                .any(|line| line.contains(&format!("gh release create {release}")))
        );
        assert!(
            operations
                .iter()
                .any(|line| line.contains(&picture.original()))
        );
        assert!(
            operations
                .iter()
                .any(|line| line.contains(&picture.preview()))
        );
    }
    assert!(
        operations
            .iter()
            .any(|line| line.contains("gh release create set-2026.12"))
    );
    let catalog_bytes = server_catalog_len(&first, &second);
    let mirrored = [&first, &second]
        .iter()
        .map(|picture| picture.bytes.len() + "preview".len())
        .sum::<usize>();
    assert_eq!(document["download_bytes"], mirrored + catalog_bytes);
    assert_eq!(document["upload_bytes"], document["download_bytes"]);
    assert!(machine.calls().is_empty(), "gh was run");
    assert!(machine.user_repos().is_empty());
}

fn server_catalog_len(first: &Picture, second: &Picture) -> usize {
    set_release(SOURCE, "set-2026.12", &[first, second]).assets[0]
        .1
        .len()
}

#[test]
fn wallpaper_repo_copy_mirrors_sets() {
    let (first, second) = (
        Picture::new("first picture"),
        Picture::new("second picture"),
    );
    let server = fake_github(vec![
        set_release(SOURCE, "set-2026.12", &[&first, &second]),
        object_release(SOURCE, &[&first]),
        object_release(SOURCE, &[&second]),
        object_release(FORK, &[&first]),
    ]);
    let machine = Machine::new();
    let output = machine.copy(&["public", "--as", FORK], &server, true);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["added"], true);
    let calls = machine.calls();
    assert!(
        calls[0].starts_with(&format!(
            "repo fork {SOURCE} --clone=false --fork-name walls"
        )),
        "{calls:?}"
    );
    assert!(
        calls
            .iter()
            .all(|call| call.ends_with(&format!("token={FAKE_TOKEN}")))
    );
    assert!(
        calls.iter().all(|call| !call.contains("--clobber")),
        "no overwriting: {calls:?}"
    );
    let release = second.release();
    assert_eq!(
        machine.uploaded(&release, &second.original()),
        Some(second.bytes.clone())
    );
    assert!(machine.uploaded(&release, &second.preview()).is_some());
    assert!(
        machine
            .uploaded(&first.release(), &first.original())
            .is_none(),
        "already in the fork: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .all(|call| !call.contains(&format!("release create {}", first.release()))),
        "the release exists: {calls:?}"
    );
    let catalog_upload = machine
        .uploaded("set-2026.12", "catalog.json")
        .expect("the catalog is published");
    let published: serde_json::Value = serde_json::from_slice(&catalog_upload).expect("json");
    assert_eq!(published["images"].as_array().map(Vec::len), Some(2));
    let followed = machine.user_repos();
    assert!(followed.contains("id = \"ann-walls\"") && followed.contains("url = \"ann/walls\""));
    assert!(!String::from_utf8_lossy(&output.stdout).contains(FAKE_TOKEN));
}

#[test]
fn wallpaper_repo_no_private_in_public() {
    let picture = Picture::new("secret picture");
    let server = fake_github(vec![
        set_release("ann/secret", "set-2026.12", &[&picture]),
        object_release("ann/secret", &[&picture]),
    ]);
    let machine = Machine::new();
    machine.put_user_repos("[[repo]]\nid = \"secret\"\nurl = \"ann/secret\"\nkind = \"private\"\n");
    let before = machine.user_repos();
    let output = machine.copy(&["secret", "--as", FORK], &server, true);
    let envelope = assert_json_error(&output, &catalog(), "input.invalid");
    assert_eq!(output.status.code(), Some(2));
    assert!(envelope.error.message.contains("private"));
    assert!(machine.calls().is_empty());
    assert!(server.request_lines().is_empty(), "nothing was read");
    assert_eq!(machine.user_repos(), before);
}

#[test]
fn wallpaper_repo_copy_private_flag_on_a_public_source_is_refused() {
    let server = fake_github(Vec::new());
    let machine = Machine::new();
    let output = machine.copy(&["public", "--as", FORK, "--private"], &server, true);
    assert_json_error(&output, &catalog(), "input.invalid");
    assert!(machine.calls().is_empty());
}

#[test]
fn wallpaper_repo_copy_without_a_token_is_auth_required_before_any_write() {
    let picture = Picture::new("a picture");
    let server = fake_github(vec![
        set_release(SOURCE, "set-2026.12", &[&picture]),
        object_release(SOURCE, &[&picture]),
    ]);
    let machine = Machine::new();
    let output = machine.copy(&["public", "--as", FORK], &server, false);
    assert_json_error(&output, &catalog(), "auth.required");
    assert_eq!(output.status.code(), Some(3));
    assert!(machine.calls().is_empty());
    assert!(machine.user_repos().is_empty());
}
