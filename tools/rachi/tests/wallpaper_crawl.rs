//! `rachi wallpaper maint crawl zastavok` and the `[[crawl]]` entries of `pull` against a local listener that
//! plays zastavok.net (`RACHI_ZASTAVOK_BASE`); the image tool is the real `magick`, tests that need it stop early
//! where it is not installed. The interval of the host is 0 in `wall.toml`, so nothing sleeps.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::clone_of_fixture;
use common::server::{Reply, Server};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use rachi_wallpaper::Magick;
use serde_json::Value;

const QUICK_THROTTLE: &str = "[throttle]\ndefault = 0.0\njitter = 0.0\n";
const CATEGORY: &str = "https://zastavok.net/example/";

fn page_of(number: &str) -> String {
    format!(
        "<html><head><title>Example page</title>\n\
         <meta property=\"og:title\" content=\"Title {number}, скачать обои 3840x2160\"></head>\n\
         <body><a href=\"/download/{number}/3840x2160/\">3840x2160</a></body></html>"
    )
}

const LISTING: &str = "<html><body>\n\
    <a href=\"/example/1001.html\">first 3840x2160</a>\n\
    <a href=\"/example/1002.html\">second 3840x2160</a>\n\
    <a href=\"/example/1003.html\">third 3840x2160</a>\n</body></html>";

/// Three pictures that differ enough for the near-duplicate check, in the order of the listing.
fn pictures() -> Option<Vec<Vec<u8>>> {
    if !Magick::default().is_installed() {
        return None;
    }
    let recipes: [&[&str]; 3] = [
        &["gradient:black-white"],
        &["gradient:black-white", "-flip"],
        &["xc:white", "-fill", "black", "-draw", "rectangle 0,0 31,17"],
    ];
    recipes
        .iter()
        .map(|recipe| {
            let made = Command::new("magick")
                .args(["-size", "64x36"])
                .args(*recipe)
                .arg("png:-")
                .output()
                .ok()?;
            made.status.success().then_some(made.stdout)
        })
        .collect()
}

/// A zastavok that serves `pictures` for the pages 1001, 1002, ...; `robots` is its `robots.txt`.
fn zastavok(robots: &'static str, pictures: Vec<Vec<u8>>) -> Server {
    Server::start(Box::new(move |line| {
        let path = line.strip_prefix("GET ").unwrap_or_default();
        let picture = |number: usize| pictures.get(number - 1001).cloned().unwrap_or_default();
        match path {
            "/robots.txt" => Reply::ok(robots),
            "/example/" => Reply::ok(LISTING),
            _ if path.starts_with("/download/") => {
                let number = path.split('/').nth(2).and_then(|text| text.parse().ok());
                Reply::ok(picture(number.unwrap_or(0))).header("Content-Type", "image/png")
            }
            _ => match path
                .strip_prefix("/example/")
                .and_then(|rest| rest.strip_suffix(".html"))
            {
                Some(number) => Reply::ok(page_of(number)),
                None => Reply::status("404 Not Found"),
            },
        }
    }))
}

fn rachi_on(clone: &Path, base: &str, arguments: &[&str]) -> Output {
    fs::write(clone.join("wall.toml"), QUICK_THROTTLE).unwrap();
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "maint"])
        .args(arguments)
        .arg("--clone")
        .arg(clone)
        .arg("--json")
        .env("RACHI_ZASTAVOK_BASE", base)
        .output()
        .expect("rachi starts")
}

fn requested(server: &Server, needle: &str) -> bool {
    server
        .request_lines()
        .iter()
        .any(|line| line.contains(needle))
}

#[test]
fn crawl_cli_stores_the_pages_the_listing_names() {
    let Some(images) = pictures() else {
        eprintln!("magick is not installed: skipped");
        return;
    };
    let (_guard, clone) = clone_of_fixture();
    let server = zastavok("User-agent: *\nDisallow:\n", images);
    let output = rachi_on(
        &clone,
        &server.url(""),
        &[
            "crawl",
            "zastavok",
            CATEGORY,
            "--limit",
            "2",
            "--genre",
            "landscape",
        ],
    );
    let document = assert_json_ok(&output, ExitCode::Ok);
    let results = document["results"].as_array().expect("a results list");
    assert_eq!(results.len(), 2, "{document}");
    assert!(
        results.iter().all(|row| row["status"] == "new"),
        "{document}"
    );
    assert_eq!(results[0]["slug"], "zastavok-1001");
    assert!(!requested(&server, "/example/1003.html"));
    let library = clone.join("local/library");
    assert!(library.is_dir() && fs::read_dir(&library).unwrap().next().is_some());
}

#[test]
fn crawl_cli_respects_robots() {
    let (_guard, clone) = clone_of_fixture();
    let server = zastavok("User-agent: *\nDisallow: /example/\n", Vec::new());
    let output = rachi_on(&clone, &server.url(""), &["crawl", "zastavok", CATEGORY]);
    assert_json_error(&output, &common::catalog(), "net.unavailable");
    assert_eq!(output.status.code(), Some(1));
    let lines = server.request_lines();
    assert_eq!(lines, ["GET /robots.txt"], "{lines:?}");
}

#[test]
fn crawl_cli_skips_a_disallowed_page_and_goes_on() {
    let Some(images) = pictures() else {
        eprintln!("magick is not installed: skipped");
        return;
    };
    let (_guard, clone) = clone_of_fixture();
    let server = zastavok("User-agent: *\nDisallow: /example/1002\n", images);
    let output = rachi_on(&clone, &server.url(""), &["crawl", "zastavok", CATEGORY]);
    let document = assert_json_ok(&output, ExitCode::Failure);
    let statuses: Vec<&Value> = document["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["status"])
        .collect();
    assert_eq!(statuses, ["new", "failed", "new"], "{document}");
    assert!(!requested(&server, "/example/1002.html"));
}

#[test]
fn crawl_cli_refuses_another_host_and_a_bad_size() {
    let (_guard, clone) = clone_of_fixture();
    let nobody = "http://127.0.0.1:9";
    let host = rachi_on(
        &clone,
        nobody,
        &["crawl", "zastavok", "https://example.invalid/example/"],
    );
    assert_json_error(&host, &common::catalog(), "input.invalid");
    let size = rachi_on(
        &clone,
        nobody,
        &["crawl", "zastavok", CATEGORY, "--atleast", "huge"],
    );
    assert_json_error(&size, &common::catalog(), "input.invalid");
}

fn pull_on(clone: &Path, base: &str, arguments: &[&str]) -> Output {
    fs::write(
        clone.join("queries.toml"),
        format!("[[crawl]]\ngenre = \"landscape\"\nurl = \"{CATEGORY}\"\nlimit = 2\n"),
    )
    .unwrap();
    let mut all = vec!["pull"];
    all.extend_from_slice(arguments);
    rachi_on(clone, base, &all)
}

#[test]
fn pull_runs_a_crawl_entry() {
    let Some(images) = pictures() else {
        eprintln!("magick is not installed: skipped");
        return;
    };
    let (_guard, clone) = clone_of_fixture();
    let server = zastavok("User-agent: *\nDisallow:\n", images);
    let output = pull_on(&clone, &server.url(""), &[]);
    let document = assert_json_ok(&output, ExitCode::Ok);
    let rows = document["genres"]["landscape"]["new"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{document}");
    assert_eq!(rows[0]["id"], "zastavok/zastavok-1001");
    assert!(
        document["genres"]["landscape"]["failed"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!requested(&server, "/example/1003.html"));
}

#[test]
fn pull_dry_run_plans_a_crawl_entry_without_pictures() {
    let (_guard, clone) = clone_of_fixture();
    let server = zastavok("User-agent: *\nDisallow:\n", Vec::new());
    let output = pull_on(&clone, &server.url(""), &["--dry-run"]);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(
        document["genres"]["landscape"]["new"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(!requested(&server, "/download/"));
    assert!(!requested(&server, "/example/1001.html"));
}

#[test]
fn crawl_cli_keeps_the_interval_of_the_host() {
    let (_guard, clone) = clone_of_fixture();
    let server = zastavok("User-agent: *\nDisallow:\n", Vec::new());
    fs::write(
        clone.join("wall.toml"),
        "[throttle]\ndefault = 0.0\njitter = 0.0\n[throttle.hosts]\n\"127.0.0.1\" = 0.3\n",
    )
    .unwrap();
    let started = std::time::Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args([
            "wallpaper",
            "maint",
            "crawl",
            "zastavok",
            CATEGORY,
            "--limit",
            "1",
        ])
        .arg("--clone")
        .arg(&clone)
        .arg("--json")
        .env("RACHI_ZASTAVOK_BASE", server.url(""))
        .output()
        .expect("rachi starts");
    assert_json_ok(&output, ExitCode::Failure);
    let requests = server.request_lines().len();
    assert!(requests >= 4, "{:?}", server.request_lines());
    let least = 0.3 * (requests - 1) as f64;
    assert!(
        started.elapsed().as_secs_f64() >= least,
        "{:?}",
        started.elapsed()
    );
}
