//! `rachi wallpaper maint fetch` and `maint search` against local listeners that play Wallhaven and Pexels.
//! The API addresses are the test-only `RACHI_WALLHAVEN_API` / `RACHI_PEXELS_API`; the image tool is the real
//! `magick` and the tests that need it stop early where it is not installed.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use common::clone_of_fixture;
use common::server::{Reply, Server};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use rachi_wallpaper::Magick;
use serde_json::json;

const QUICK_THROTTLE: &str = "[throttle]\ndefault = 0.0\njitter = 0.0\n";

fn wallhaven_answer(id: &str, image: &str, width: u32, height: u32) -> String {
    json!({"data": {
        "id": id, "url": format!("https://wallhaven.cc/w/{id}"), "path": image,
        "category": "general", "purity": "sfw", "dimension_x": width, "dimension_y": height,
        "uploader": {"username": "someone"}, "tags": [{"name": "forest"}]}})
    .to_string()
}

/// A wallhaven whose pictures are all vertical, so that every one is skipped by the filter without a download.
fn vertical_wallhaven() -> Server {
    Server::start(Box::new(|line| {
        let path = line.strip_prefix("GET ").unwrap_or_default();
        if path.starts_with("/search") {
            let body = json!({"data": [{"id": "aaa111"}, {"id": "bbb222"}, {"id": "ccc333"}],
                "meta": {"last_page": 1}});
            return Reply::ok(body.to_string());
        }
        match path.strip_prefix("/w/") {
            Some(id) if id != "ghost" => {
                Reply::ok(wallhaven_answer(id, "http://127.0.0.1:9/x.png", 1080, 1920))
            }
            _ => Reply::status("404 Not Found"),
        }
    }))
}

fn rachi_on(clone: &Path, wallhaven: &str, arguments: &[&str]) -> Output {
    fs::write(clone.join("wall.toml"), QUICK_THROTTLE).unwrap();
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "maint"])
        .args(arguments)
        .arg("--clone")
        .arg(clone)
        .arg("--json")
        .env("RACHI_WALLHAVEN_API", wallhaven)
        .env_remove("PEXELS_API_KEY")
        .output()
        .expect("rachi starts")
}

#[test]
fn maint_fetch_json_results() {
    let (_guard, clone) = clone_of_fixture();
    let server = vertical_wallhaven();
    let output = rachi_on(
        &clone,
        &server.url(""),
        &[
            "fetch",
            "https://wallhaven.cc/w/aaa111",
            "https://wallhaven.cc/w/ghost",
        ],
    );
    let document = assert_json_ok(&output, ExitCode::Failure);
    let results = document["results"].as_array().expect("a results list");
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["status"], "skipped");
    assert_eq!(results[0]["slug"], "wallhaven-aaa111");
    assert!(
        results[0]["reason"]
            .as_str()
            .unwrap()
            .starts_with("filtered: vertical")
    );
    assert_eq!(results[1]["status"], "failed");
    assert_eq!(results[1]["code"], 1);
    assert_eq!(results[1]["url"], "https://wallhaven.cc/w/ghost");
    assert!(document["notes"].is_array());
}

#[test]
fn maint_fetch_all_skipped_exits_ok() {
    let (_guard, clone) = clone_of_fixture();
    let server = vertical_wallhaven();
    let output = rachi_on(
        &clone,
        &server.url(""),
        &["fetch", "https://wallhaven.cc/w/aaa111"],
    );
    assert_json_ok(&output, ExitCode::Ok);
}

#[test]
fn maint_fetch_bad_size_is_invalid_input() {
    let (_guard, clone) = clone_of_fixture();
    let output = rachi_on(
        &clone,
        "http://127.0.0.1:9",
        &[
            "fetch",
            "https://wallhaven.cc/w/aaa111",
            "--atleast",
            "huge",
        ],
    );
    assert_json_error(&output, &common::catalog(), "input.invalid");
}

#[test]
fn maint_search_limit_respected() {
    let (_guard, clone) = clone_of_fixture();
    let server = vertical_wallhaven();
    let output = rachi_on(
        &clone,
        &server.url(""),
        &["search", "wallhaven", "forest", "--limit", "2"],
    );
    let document = assert_json_ok(&output, ExitCode::Ok);
    let results = document["results"].as_array().expect("a results list");
    assert_eq!(results.len(), 2);
    assert_eq!(results[1]["slug"], "wallhaven-bbb222");
    let seen = server.request_lines();
    assert!(
        seen.iter().any(|line| line.contains("/w/bbb222")),
        "{seen:?}"
    );
    assert!(!seen.iter().any(|line| line.contains("ccc333")), "{seen:?}");
}

#[test]
fn maint_search_pexels_needs_a_key() {
    let (_guard, clone) = clone_of_fixture();
    let output = rachi_on(
        &clone,
        "http://127.0.0.1:9",
        &["search", "pexels", "forest"],
    );
    assert_json_error(&output, &common::catalog(), "auth.required");
}

fn png_of_magick() -> Option<Vec<u8>> {
    if !Magick::default().is_installed() {
        return None;
    }
    let made = Command::new("magick")
        .args(["-size", "64x36", "gradient:red-blue", "png:-"])
        .output()
        .ok()?;
    made.status.success().then_some(made.stdout)
}

#[test]
fn maint_fetch_stores_an_image_and_refreshes_the_library() {
    let Some(image) = png_of_magick() else {
        eprintln!("magick is not installed: skipped");
        return;
    };
    let (_guard, clone) = clone_of_fixture();
    let own_address = Arc::new(Mutex::new(String::new()));
    let address = own_address.clone();
    let server = Server::start(Box::new(move |line| {
        let path = line.strip_prefix("GET ").unwrap_or_default();
        if path == "/img.png" {
            return Reply::ok(image.clone()).header("Content-Type", "image/png");
        }
        let image_url = format!("{}/img.png", address.lock().unwrap());
        match path.strip_prefix("/w/") {
            Some(id) => Reply::ok(wallhaven_answer(id, &image_url, 64, 36)),
            None => Reply::status("404 Not Found"),
        }
    }));
    *own_address.lock().unwrap() = server.url("");
    let output = rachi_on(
        &clone,
        &server.url(""),
        &["fetch", "https://wallhaven.cc/w/fake9"],
    );
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["results"][0]["status"], "new", "{document}");
    assert!(document["results"][0]["sha256"].is_string());
    let library = clone.join("local/library");
    assert!(library.is_dir() && fs::read_dir(&library).unwrap().next().is_some());
    let again = rachi_on(
        &clone,
        &server.url(""),
        &["fetch", "https://wallhaven.cc/w/fake9"],
    );
    let document = assert_json_ok(&again, ExitCode::Ok);
    assert_eq!(document["results"][0]["status"], "skipped");
}
