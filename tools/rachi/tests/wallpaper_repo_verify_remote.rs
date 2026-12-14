//! `rachi wallpaper repo verify <id>` (no `--clone`) reads a registered repository through a local fake
//! GitHub; the same pictures served from a clone give the same findings.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use common::server::{Reply, Server};
use common::{catalog, clone_of_fixture};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use tempfile::TempDir;

const PUBLIC: &str = "rachi-os/rachi-wallpapers";
const QUICK_THROTTLE: &str = "[throttle]\ndefault = 0.0\njitter = 0.0\n";
const SET_TAG: &str = "set-2026.12";

/// The three pictures of the fixture: one whole, one whose asset lies about its digest, one without an asset.
const PICTURES: [(&str, char, Condition); 3] = [
    ("a-001", 'a', Condition::Whole),
    ("b-002", 'b', Condition::WrongDigest),
    ("c-003", 'c', Condition::NoAsset),
];

#[derive(Clone, Copy)]
enum Condition {
    Whole,
    WrongDigest,
    NoAsset,
}

fn sha_of(digit: char) -> String {
    digit.to_string().repeat(64)
}

fn sources_text() -> String {
    PICTURES
        .iter()
        .map(|(id, digit, _)| {
            format!(
                "[[image]]\nid = \"{id}\"\nlicence = \"CC0-1.0\"\nauthor = \"Ann\"\nsource = \"https://example.org/{id}\"\nsha256 = \"{}\"\n",
                sha_of(*digit)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn catalog_text() -> String {
    let images: Vec<String> = PICTURES
        .iter()
        .map(|(id, digit, _)| format!(r#"{{"id":"{id}","sha256":"{}"}}"#, sha_of(*digit)))
        .collect();
    format!(r#"{{"images":[{}]}}"#, images.join(","))
}

fn objects_assets(tag: &str) -> Option<Vec<String>> {
    let digit = tag.strip_prefix("objects-")?.chars().next()?;
    let rows: Vec<String> = PICTURES
        .iter()
        .filter(|(_, picture, _)| *picture == digit)
        .filter_map(|(_, picture, condition)| {
            let sha = sha_of(*picture);
            let digest = match condition {
                Condition::Whole => sha.clone(),
                Condition::WrongDigest => "0".repeat(64),
                Condition::NoAsset => return None,
            };
            Some(format!(
                r#"{{"name":"{sha}.jpg","digest":"sha256:{digest}","browser_download_url":"unused"}}"#
            ))
        })
        .collect();
    Some(rows)
}

fn fake_github() -> Server {
    let address = Arc::new(Mutex::new(String::new()));
    let own = address.clone();
    let server = Server::start(Box::new(move |line| {
        let address = own.lock().expect("address").clone();
        answer(&address, line)
    }));
    *address.lock().expect("address") = server.url("");
    server
}

fn answer(address: &str, line: &str) -> Reply {
    let base = format!("/repos/{PUBLIC}");
    let Some(path) = line.strip_prefix("GET ") else {
        return Reply::status("404 Not Found");
    };
    if path == format!("{base}/releases?per_page=100&page=1") {
        return Reply::ok(format!(r#"[{{"tag_name":"{SET_TAG}"}}]"#));
    }
    if path == format!("{base}/releases/tags/{SET_TAG}") {
        return Reply::ok(r#"{"id":1}"#);
    }
    if path == format!("{base}/releases/1/assets?per_page=100&page=1") {
        return Reply::ok(format!(
            r#"[{{"name":"catalog.json","browser_download_url":"{address}/files/catalog.json"}}]"#
        ));
    }
    if path == "/files/catalog.json" {
        return Reply::ok(catalog_text());
    }
    if let Some(tag) = path
        .strip_prefix(&format!("{base}/releases/tags/"))
        .filter(|tag| tag.starts_with("objects-"))
    {
        let digit = tag.chars().last().and_then(|letter| letter.to_digit(16));
        return Reply::ok(format!(r#"{{"id":{}}}"#, 100 + digit.unwrap_or(0)));
    }
    if let Some(rest) = path.strip_prefix(&format!("{base}/releases/"))
        && let Some((id, _)) = rest.split_once("/assets")
        && let Ok(number) = id.parse::<u32>()
        && number >= 100
    {
        let tag = format!("objects-{}", char::from_digit(number - 100, 16).unwrap());
        if let Some(rows) = objects_assets(&tag) {
            return Reply::ok(format!("[{}]", rows.join(",")));
        }
    }
    Reply::status("404 Not Found")
}

fn rachi(arguments: &[&str], server_url: &str, home: &Path) -> Output {
    let empty_path = home.join("no-programs");
    fs::create_dir_all(&empty_path).expect("an empty folder");
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "repo", "verify"])
        .args(arguments)
        .arg("--json")
        .env_clear()
        .env("HOME", home.join("home"))
        .env("PATH", &empty_path)
        .env("RACHI_GITHUB_API", server_url)
        .env("RACHI_NO_KEYRING", "1")
        .output()
        .expect("rachi starts")
}

fn closed_port() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    format!("http://{}", listener.local_addr().expect("an address"))
}

#[test]
fn wallpaper_repo_verify_remote_equals_local() {
    let server = fake_github();
    let (guard, clone) = clone_of_fixture();
    fs::write(clone.join("sources.toml"), sources_text()).expect("sources");
    fs::write(clone.join("wall.toml"), QUICK_THROTTLE).expect("wall.toml");
    let sandbox = TempDir::new().expect("a sandbox");

    let local = rachi(
        &["--releases", "--clone", clone.to_str().expect("UTF-8")],
        &server.url(""),
        sandbox.path(),
    );
    let remote = rachi(&["public"], &server.url(""), sandbox.path());

    let local = assert_json_ok(&local, ExitCode::ProblemsFound);
    let remote = assert_json_ok(&remote, ExitCode::ProblemsFound);
    assert_eq!(
        local["releases"]["missing"].as_array().expect("list").len(),
        1
    );
    assert_eq!(
        local["releases"]["mismatched"]
            .as_array()
            .expect("list")
            .len(),
        1
    );
    assert_eq!(remote, local);
    drop(guard);
}

#[test]
fn remote_verify_refuses_checks_that_need_a_clone() {
    let sandbox = TempDir::new().expect("a sandbox");
    let output = rachi(&["public", "--licences"], &closed_port(), sandbox.path());
    assert_json_error(&output, &catalog(), "input.invalid");
}

#[test]
fn remote_verify_of_an_unknown_repository_is_input_invalid() {
    let sandbox = TempDir::new().expect("a sandbox");
    let output = rachi(&["nowhere"], &closed_port(), sandbox.path());
    assert_json_error(&output, &catalog(), "input.invalid");
}

#[test]
fn remote_verify_with_a_closed_port_is_net_unavailable() {
    let sandbox = TempDir::new().expect("a sandbox");
    let output = rachi(&["public"], &closed_port(), sandbox.path());
    assert_json_error(&output, &catalog(), "net.unavailable");
}
