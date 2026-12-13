//! `rachi wallpaper maint pull` against a local listener that plays Wallhaven (no real host is reached).

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::clone_of_fixture;
use common::server::{Reply, Server};
use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use serde_json::json;

const QUERIES: &str = "[[query]]\ngenre = \"landscape\"\nsource = \"wallhaven\"\nq = \"forest\"\nlimit = 2\n\n\
[[query]]\ngenre = \"night\"\nsource = \"wallhaven\"\nq = \"stars\"\nlimit = 1\n";

/// A wallhaven whose pictures are all vertical: every one is filtered without a download.
fn vertical_wallhaven() -> Server {
    Server::start(Box::new(|line| {
        let path = line.strip_prefix("GET ").unwrap_or_default();
        if path.starts_with("/search") {
            let body = json!({"data": [{"id": "aaa111"}, {"id": "bbb222"}, {"id": "ccc333"}],
                "meta": {"last_page": 1}});
            return Reply::ok(body.to_string());
        }
        match path.strip_prefix("/w/") {
            Some(id) => Reply::ok(
                json!({"data": {"id": id, "url": format!("https://wallhaven.cc/w/{id}"),
                    "path": "http://127.0.0.1:9/x.png", "category": "general", "purity": "sfw",
                    "dimension_x": 1080, "dimension_y": 1920, "uploader": {"username": "someone"},
                    "tags": []}})
                .to_string(),
            ),
            None => Reply::status("404 Not Found"),
        }
    }))
}

fn pull(clone: &Path, wallhaven: &str, arguments: &[&str]) -> Output {
    fs::write(
        clone.join("wall.toml"),
        "[throttle]\ndefault = 0.0\njitter = 0.0\n",
    )
    .unwrap();
    fs::write(clone.join("queries.toml"), QUERIES).unwrap();
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "maint", "pull"])
        .args(arguments)
        .arg("--clone")
        .arg(clone)
        .arg("--json")
        .env("RACHI_WALLHAVEN_API", wallhaven)
        .output()
        .expect("rachi starts")
}

#[test]
fn pull_dry_run_plans_and_writes_nothing() {
    let (_guard, clone) = clone_of_fixture();
    let server = vertical_wallhaven();
    let output = pull(&clone, &server.url(""), &["--dry-run"]);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(
        document["genres"]["landscape"]["new"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        document["genres"]["night"]["new"].as_array().unwrap().len(),
        1
    );
    assert_eq!(document["review"], serde_json::Value::Null);
    assert!(!clone.join("local/state.json").exists());
    assert!(
        !server
            .request_lines()
            .iter()
            .any(|line| line.contains("/w/"))
    );
}

#[test]
fn pull_genre_filter_runs_one_genre_and_a_second_run_resumes() {
    let (_guard, clone) = clone_of_fixture();
    let server = vertical_wallhaven();
    let first = pull(&clone, &server.url(""), &["--genre", "landscape"]);
    let document = assert_json_ok(&first, ExitCode::Ok);
    let rows = document["genres"]["landscape"]["skipped"]
        .as_array()
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["id"], "wallhaven/wallhaven-aaa111");
    assert!(document["genres"]["night"].is_null());
    assert!(clone.join("local/review.html").is_file());
    assert!(
        fs::read_to_string(clone.join("local/state.json"))
            .unwrap()
            .contains("landscape/wallhaven/forest")
    );
    let second = pull(&clone, &server.url(""), &["--genre", "landscape"]);
    let document = assert_json_ok(&second, ExitCode::Ok);
    assert!(
        document["notes"][0]
            .as_str()
            .unwrap()
            .contains("finished in an earlier run")
    );
}
