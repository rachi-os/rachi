//! `rachi wallpaper repo verify` on a copy of the fixture repository of `rachi-wallpaper`, against the
//! goldens the Python `wall` wrote for it.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::server::{Reply, Server};
use common::{catalog, clone_of_fixture};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};
use serde_json::Value;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/rachi-wallpaper/tests/fixtures")
}

fn golden(name: &str) -> Value {
    let text = fs::read_to_string(fixtures().join("goldens").join(format!("{name}.json")))
        .expect("a golden");
    let golden: Value = serde_json::from_str(&text).expect("a golden is JSON");
    golden["output"].clone()
}

fn verify(clone: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "repo", "verify"])
        .args(arguments)
        .arg("--clone")
        .arg(clone)
        .env("LANG", "C")
        .env("LC_ALL", "C")
        .output()
        .expect("rachi starts")
}

#[test]
fn wallpaper_repo_verify_matches_wall() {
    let (_guard, clone) = clone_of_fixture();

    let json = verify(&clone, &["--licences", "--json"]);
    let document = assert_json_ok(&json, ExitCode::ProblemsFound);
    assert_eq!(document, golden("verify-licences"));

    let plain = verify(&clone, &["--licences"]);
    assert_eq!(plain.status.code(), Some(4));
    let printed = String::from_utf8(plain.stdout).expect("UTF-8");
    assert_eq!(
        Value::String(printed.trim_end().to_owned()),
        golden("verify-licences-text")
    );
}

#[test]
fn verify_json_snapshot() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(
        &verify(&clone, &["--licences", "--json"]),
        ExitCode::ProblemsFound,
    );
    insta::assert_json_snapshot!(document);
}

#[test]
fn verify_without_a_check_is_invalid_input() {
    let (_guard, clone) = clone_of_fixture();
    assert_json_error(&verify(&clone, &["--json"]), &catalog(), "input.invalid");
}

const API_VARIABLE: &str = "RACHI_GITHUB_API";
const QUICK_THROTTLE: &str = "[throttle]\ndefault = 0.0\njitter = 0.0\n";

fn verify_against(clone: &Path, api: &str, arguments: &[&str]) -> Output {
    fs::write(clone.join("wall.toml"), QUICK_THROTTLE).unwrap();
    Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["wallpaper", "repo", "verify"])
        .args(arguments)
        .arg("--clone")
        .arg(clone)
        .env("LANG", "C")
        .env("LC_ALL", "C")
        .env(API_VARIABLE, api)
        .env_remove("GITHUB_TOKEN")
        .output()
        .expect("rachi starts")
}

/// The sha256 of every entry of the fixture, as the releases would list them: `(sha, digest)`.
fn fixture_shas(clone: &Path) -> Vec<String> {
    let text = fs::read_to_string(clone.join("sources.toml")).unwrap();
    text.lines()
        .filter_map(|line| line.strip_prefix("sha256 = \""))
        .map(|rest| rest.trim_end_matches('"').to_owned())
        .collect()
}

/// A GitHub that lists, for every release `objects-<hex>`, the assets of the shas starting with that digit.
fn github_of(shas: Vec<String>, spoiled: Option<String>) -> Server {
    const SLUG: &str = "/repos/rachi-os/rachi-wallpapers/releases/";
    Server::start(Box::new(move |line| {
        let path = line.strip_prefix("GET ").unwrap_or_default();
        let Some(rest) = path.strip_prefix(SLUG) else {
            return Reply::status("404 Not Found");
        };
        if let Some(tag) = rest.strip_prefix("tags/objects-") {
            return Reply::ok(format!(
                "{{\"id\":{}}}",
                u32::from_str_radix(tag, 16).unwrap()
            ));
        }
        let id = rest.split('/').next().unwrap_or_default();
        let digit = char::from_digit(id.parse().unwrap(), 16).unwrap();
        let rows: Vec<String> = shas
            .iter()
            .filter(|sha| sha.starts_with(digit))
            .map(|sha| {
                let digest = if spoiled.as_ref() == Some(sha) {
                    "0".repeat(64)
                } else {
                    sha.clone()
                };
                format!("{{\"name\":\"{sha}.jpg\",\"digest\":\"sha256:{digest}\"}}")
            })
            .collect();
        Reply::ok(format!("[{}]", rows.join(",")))
    }))
}

#[test]
fn verify_releases_matching_digests_is_ok() {
    let (_guard, clone) = clone_of_fixture();
    let github = github_of(fixture_shas(&clone), None);
    let output = verify_against(&clone, &github.url(""), &["--releases", "--json"]);
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert_eq!(document["releases"]["mismatched"], serde_json::json!([]));
    assert_eq!(document["releases"]["missing"], serde_json::json!([]));
}

#[test]
fn verify_releases_digest_mismatch_is_problems_found() {
    let (_guard, clone) = clone_of_fixture();
    let shas = fixture_shas(&clone);
    let github = github_of(shas.clone(), Some(shas[0].clone()));
    let output = verify_against(&clone, &github.url(""), &["--releases", "--json"]);
    let document = assert_json_ok(&output, ExitCode::ProblemsFound);
    assert_eq!(
        document["releases"]["mismatched"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn verify_releases_unreachable_is_net_unavailable() {
    let (_guard, clone) = clone_of_fixture();
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let output = verify_against(&clone, &closed, &["--releases", "--json"]);
    assert_json_error(&output, &catalog(), "net.unavailable");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn an_unknown_store_is_invalid_input() {
    let (_guard, clone) = clone_of_fixture();
    assert_json_error(
        &verify(&clone, &["nowhere", "--licences", "--json"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn schema_wallpaper_is_one_document() {
    let output = Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["schema", "wallpaper"])
        .output()
        .expect("rachi starts");
    let document = assert_json_ok(&output, ExitCode::Ok);
    assert!(document["commands"]["repo verify"].is_object());
    insta::assert_json_snapshot!("schema_wallpaper", document);
}

fn maint(clone: Option<&Path>, arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
    command.args(["wallpaper", "maint"]).args(arguments);
    if let Some(clone) = clone {
        command.arg("--clone").arg(clone);
    }
    command
        .arg("--json")
        .env("LANG", "C")
        .env("LC_ALL", "C")
        .output()
        .expect("rachi starts")
}

fn files_of(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for child in fs::read_dir(next).unwrap() {
            let path = child.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[test]
fn maint_gc_dry_run_changes_nothing() {
    let (_guard, clone) = clone_of_fixture();
    let before = files_of(&clone);
    let document = assert_json_ok(&maint(Some(&clone), &["gc", "--dry-run"]), ExitCode::Ok);
    assert_eq!(document["deleted"], false);
    assert!(!document["objects"].as_array().unwrap().is_empty());
    assert_eq!(files_of(&clone), before);
}

#[test]
fn maint_outside_clone_refused_code_2() {
    let guard = tempfile::tempdir().unwrap();
    assert_json_error(
        &maint(Some(guard.path()), &["inbox"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn maint_inbox_lists_the_fixture_entries() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(&maint(Some(&clone), &["inbox"]), ExitCode::Ok);
    assert_eq!(document["entries"].as_array().unwrap().len(), 3);
}

#[test]
fn maint_reject_moves_an_entry_and_records_it() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(
        &maint(
            Some(&clone),
            &["reject", "city-001", "ghost", "--reason", "no"],
        ),
        ExitCode::Ok,
    );
    assert_eq!(document["rejected"][0], "fixture/city-001");
    assert_eq!(document["unknown"][0], "ghost");
    assert!(
        clone
            .join("local/rejected/fixture/city-001/meta.json")
            .is_file()
    );
    let records: Value =
        serde_json::from_str(&fs::read_to_string(clone.join("local/rejected.json")).unwrap())
            .unwrap();
    assert_eq!(records[0]["reason"], "no");
    let stamp = records[0]["rejected_at"].as_str().unwrap();
    assert_eq!(stamp.len(), 20);
    assert!(stamp.ends_with('Z'));
}

#[test]
fn maint_reject_without_names_is_invalid_input() {
    let (_guard, clone) = clone_of_fixture();
    assert_json_error(
        &maint(Some(&clone), &["reject"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn maint_review_writes_the_page() {
    let (_guard, clone) = clone_of_fixture();
    let document = assert_json_ok(&maint(Some(&clone), &["review"]), ExitCode::Ok);
    assert_eq!(document["images"], 3);
    assert!(clone.join("local/review.html").is_file());
}

fn with_private_store(clone: &Path) {
    fs::copy(
        fixtures().join("stores-private.toml"),
        clone.join("local/stores.toml"),
    )
    .expect("the private store");
}

#[test]
fn maint_add_writes_the_block_to_the_private_store() {
    let (_guard, clone) = clone_of_fixture();
    with_private_store(&clone);
    let public_before = fs::read_to_string(clone.join("sources.toml")).unwrap();
    let document = assert_json_ok(
        &maint(
            Some(&clone),
            &["add", "city-001", "--genre", "city", "--store", "private"],
        ),
        ExitCode::Ok,
    );
    assert_eq!(document["id"], "city-001");
    assert_eq!(document["licence"], "CC-BY-4.0");
    let written = fs::read_to_string(clone.join("local/sources-private.toml")).unwrap();
    assert!(written.ends_with(document["entry"].as_str().unwrap()));
    assert_eq!(
        fs::read_to_string(clone.join("sources.toml")).unwrap(),
        public_before
    );
}

#[test]
fn maint_add_dry_run_writes_nothing() {
    let (_guard, clone) = clone_of_fixture();
    with_private_store(&clone);
    let document = assert_json_ok(
        &maint(
            Some(&clone),
            &[
                "add",
                "city-001",
                "--genre",
                "city",
                "--store",
                "private",
                "--dry-run",
            ],
        ),
        ExitCode::Ok,
    );
    assert_eq!(document["dry_run"], true);
    assert!(!clone.join("local/sources-private.toml").exists());
}

#[test]
fn maint_add_to_the_public_store_refuses_a_small_image() {
    let (_guard, clone) = clone_of_fixture();
    assert_json_error(
        &maint(Some(&clone), &["add", "city-001", "--genre", "landscape"]),
        &catalog(),
        "input.invalid",
    );
}

#[test]
fn maint_add_needs_a_genre_and_all_inbox_takes_none() {
    let (_guard, clone) = clone_of_fixture();
    for arguments in [
        &["add", "city-001"][..],
        &["add", "--all-inbox", "city-001"],
        &["add", "--all-inbox", "--pick", "2"],
        &["add", "city-001", "--genre", "city", "--pick", "2"],
    ] {
        assert_json_error(&maint(Some(&clone), arguments), &catalog(), "input.invalid");
    }
}

/// The fixture inbox is all in the public sources file; an empty one makes the entries new.
fn with_private_store_and_empty_public(clone: &Path) {
    with_private_store(clone);
    fs::write(clone.join("sources.toml"), "# empty\n").expect("the public sources");
}

#[test]
fn maint_add_all_inbox_dry_run_prints_names() {
    let (_guard, clone) = clone_of_fixture();
    with_private_store_and_empty_public(&clone);
    let document = assert_json_ok(
        &maint(
            Some(&clone),
            &["add", "--all-inbox", "--store", "private", "--dry-run"],
        ),
        ExitCode::Ok,
    );
    assert_eq!(
        document["picked"],
        serde_json::json!(["abstract-001", "city-001", "landscape-001"])
    );
    assert_eq!(document["added"], 0);
    assert!(!clone.join("local/sources-private.toml").exists());
}

#[test]
fn maint_add_all_inbox_pick_spreads_and_writes() {
    let (_guard, clone) = clone_of_fixture();
    with_private_store_and_empty_public(&clone);
    let document = assert_json_ok(
        &maint(
            Some(&clone),
            &[
                "add",
                "--all-inbox",
                "--store",
                "private",
                "--pick",
                "2",
                "--spread",
                "genres",
            ],
        ),
        ExitCode::Ok,
    );
    assert_eq!(document["added"], 2);
    assert_eq!(document["candidates"], 3);
    let written = fs::read_to_string(clone.join("local/sources-private.toml")).unwrap();
    assert_eq!(written.matches("[[image]]").count(), 2);
}
