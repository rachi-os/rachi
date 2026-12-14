//! `rachi wallpaper repo sync` against a local fake GitHub: no real network, keyring or `gh`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use common::catalog;
use common::server::{Reply, Server};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use tempfile::TempDir;

const PUBLIC: &str = "rachi-os/rachi-wallpapers";
const MINE: &str = "ann/walls";

/// A picture: its bytes, their sha256 and the file names a release holds for it.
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
}

/// One release of the fake GitHub: `set-YYYY.MM` carries `catalog.json`, `objects-<hex>` the pictures.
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

/// The objects release of the picture's first digit, with its original served as `served`.
fn object_release(slug: &'static str, picture: &Picture, served: &[u8]) -> Release {
    Release {
        slug,
        tag: format!("objects-{}", &picture.sha256[..1]),
        assets: vec![
            (picture.original(), served.to_vec()),
            (picture.preview(), b"preview".to_vec()),
        ],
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
                .map(|(name, _)| {
                    let url = format!("{address}{}", file_path(release, name));
                    format!(r#"{{"name":"{name}","browser_download_url":"{url}"}}"#)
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
        Self {
            directory: TempDir::new().expect("a sandbox"),
        }
    }

    fn home(&self) -> PathBuf {
        self.directory.path().join("home")
    }

    fn user_repos(&self, content: &str) {
        let file = self.home().join(".config/rachi/wallpapers/repos.toml");
        fs::create_dir_all(file.parent().expect("a folder")).expect("folders");
        fs::write(file, content).expect("a file");
    }

    fn objects(&self) -> PathBuf {
        self.home().join(".local/share/rachi/wallpapers/objects")
    }

    fn previews(&self) -> PathBuf {
        self.home().join(".cache/rachi/wallpapers")
    }

    fn set_file(&self, repo: &str, tag: &str) -> PathBuf {
        self.home().join(format!(
            ".local/share/rachi/wallpapers/repos/{repo}/sets/{tag}.json"
        ))
    }

    fn sync(&self, arguments: &[&str], server: &Server) -> Output {
        let empty_path = self.directory.path().join("no-programs");
        fs::create_dir_all(&empty_path).expect("an empty folder");
        Command::new(env!("CARGO_BIN_EXE_rachi"))
            .args(["wallpaper", "repo", "sync"])
            .args(arguments)
            .args(["--json", "--root"])
            .arg(self.directory.path().join("system"))
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", &empty_path)
            .env("RACHI_GITHUB_API", server.url(""))
            .env("RACHI_NO_KEYRING", "1")
            .output()
            .expect("rachi starts")
    }
}

fn file_requests(server: &Server, name: &str) -> usize {
    server
        .request_lines()
        .iter()
        .filter(|line| line.starts_with("GET /files/") && line.ends_with(name))
        .count()
}

fn downloads_besides_catalogs(server: &Server) -> usize {
    server
        .request_lines()
        .iter()
        .filter(|line| line.starts_with("GET /files/") && !line.ends_with("catalog.json"))
        .count()
}

fn exists(path: &Path) -> bool {
    path.exists()
}

#[test]
fn wallpaper_repo_sync_verifies_sha256() {
    let (good, bad) = (Picture::new("good picture"), Picture::new("bad picture"));
    let server = fake_github(vec![
        set_release(PUBLIC, "set-2026.12", &[&good, &bad]),
        object_release(PUBLIC, &good, &good.bytes),
        object_release(PUBLIC, &bad, b"swapped on the way"),
    ]);
    let machine = Machine::new();
    let output = machine.sync(&["--originals"], &server);
    let envelope = assert_json_error(&output, &catalog(), "wallpaper.hash_mismatch");
    assert_eq!(envelope.error.code, ExitCode::Failure);
    assert_eq!(envelope.error.details["expected"], bad.sha256.as_str());
    assert!(exists(&machine.objects().join(good.original())));
    assert!(!exists(&machine.objects().join(bad.original())));
    assert!(!exists(
        &machine.objects().join(format!("{}.part", bad.original()))
    ));
    assert!(exists(&machine.set_file("public", "set-2026.12")));
    assert!(exists(&machine.previews().join(good.preview())));
}

#[test]
fn wallpaper_set_update_no_redownload() {
    let (kept, old, new) = (
        Picture::new("kept picture"),
        Picture::new("old picture"),
        Picture::new("new picture"),
    );
    let server = fake_github(vec![
        set_release(PUBLIC, "set-2026.11", &[&kept, &old]),
        set_release(PUBLIC, "set-2026.12", &[&kept, &new]),
        object_release(PUBLIC, &kept, &kept.bytes),
        object_release(PUBLIC, &old, &old.bytes),
        object_release(PUBLIC, &new, &new.bytes),
    ]);
    let machine = Machine::new();
    let first = machine.sync(&["--sets", "set-2026.11", "--originals"], &server);
    assert_json_ok(&first, ExitCode::Ok);
    let second = machine.sync(&["--originals"], &server);
    let document = assert_json_ok(&second, ExitCode::Ok);
    assert_eq!(
        document["repos"][0]["sets"],
        serde_json::json!(["set-2026.12"])
    );
    assert_eq!(file_requests(&server, &kept.original()), 1);
    assert_eq!(file_requests(&server, &new.original()), 1);
    assert!(exists(&machine.set_file("public", "set-2026.11")));
    assert!(exists(&machine.set_file("public", "set-2026.12")));
    let before = downloads_besides_catalogs(&server);
    assert_json_ok(&machine.sync(&["--originals"], &server), ExitCode::Ok);
    assert_eq!(downloads_besides_catalogs(&server), before);
}

#[test]
fn sync_shared_object_downloaded_once() {
    let (shared, own) = (Picture::new("shared picture"), Picture::new("own picture"));
    let server = fake_github(vec![
        set_release(PUBLIC, "set-2026.12", &[&shared]),
        object_release(PUBLIC, &shared, &shared.bytes),
        set_release(MINE, "set-2026.12", &[&shared, &own]),
        object_release(MINE, &shared, &shared.bytes),
        object_release(MINE, &own, &own.bytes),
    ]);
    let machine = Machine::new();
    machine.user_repos(&format!("[[repo]]\nid = \"mine\"\nurl = \"{MINE}\"\n"));
    let output = machine.sync(&["--originals"], &server);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["repos"].as_array().expect("repos").len(), 2);
    assert_eq!(file_requests(&server, &shared.original()), 1);
    assert_eq!(file_requests(&server, &own.original()), 1);
    assert!(exists(&machine.set_file("mine", "set-2026.12")));
}

#[test]
fn sync_dry_run_lists_and_writes_nothing() {
    let picture = Picture::new("a picture");
    let server = fake_github(vec![
        set_release(PUBLIC, "set-2026.12", &[&picture]),
        object_release(PUBLIC, &picture, &picture.bytes),
    ]);
    let machine = Machine::new();
    let output = machine.sync(&["--originals", "--dry-run"], &server);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["dry_run"], true);
    let listed = document["repos"][0]["would_download"].clone();
    assert_eq!(
        listed,
        serde_json::json!([picture.preview(), picture.original()])
    );
    assert_eq!(downloads_besides_catalogs(&server), 0);
    assert!(!exists(&machine.home().join(".local")));
    assert!(!exists(&machine.home().join(".cache")));
}

#[test]
fn sync_reads_the_mirror_first() {
    let picture = Picture::new("mirrored picture");
    let server = fake_github(vec![
        set_release(PUBLIC, "set-2026.12", &[&picture]),
        object_release(PUBLIC, &picture, &picture.bytes),
        object_release("bob/mirror", &picture, &picture.bytes),
    ]);
    let machine = Machine::new();
    machine.user_repos("[[repo]]\nid = \"public\"\nmirror = \"bob/mirror\"\n");
    assert_json_ok(&machine.sync(&["--originals"], &server), ExitCode::Ok);
    let from_mirror = server
        .request_lines()
        .iter()
        .filter(|line| line.starts_with("GET /files/bob/mirror/") && line.ends_with(".jpg"))
        .count();
    assert_eq!(from_mirror, 1);
    assert_eq!(
        file_requests(&server, &picture.original()),
        1,
        "the source is not asked for what the mirror gave"
    );
}

#[test]
fn an_unknown_repository_is_input_invalid() {
    let server = fake_github(Vec::new());
    let machine = Machine::new();
    let output = machine.sync(&["nowhere"], &server);
    assert_json_error(&output, &catalog(), "input.invalid");
}
