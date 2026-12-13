//! The tool as a process. The fake niri and the bridge are other crates, so
//! their binaries are not `CARGO_BIN_EXE_*` here: they are looked up beside
//! this crate's own binary, and built once with cargo when they are not there.

use std::path::PathBuf;
use std::process::Command;

use rachi_wm::contract::CASES;
use serde_json::Value;

const TOOL: &str = env!("CARGO_BIN_EXE_rachi-wm-contract");

fn beside_the_tool(program: &str) -> PathBuf {
    PathBuf::from(TOOL).with_file_name(program)
}

fn built(program: &str, package: &str, features: &[&str]) -> PathBuf {
    let path = beside_the_tool(program);
    if !path.exists() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut build = Command::new(cargo);
        build.args(["build", "-q", "-p", package, "--bin", program]);
        if !features.is_empty() {
            build.args(["--features", &features.join(",")]);
        }
        assert!(build.status().unwrap().success(), "building {program}");
    }
    path
}

#[test]
fn list_prints_the_names_of_the_cases() {
    let output = Command::new(TOOL).arg("--list").output().unwrap();
    assert!(output.status.success());
    let printed = String::from_utf8(output.stdout).unwrap();
    let names: Vec<&str> = printed.lines().collect();
    let expected: Vec<&str> = CASES.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, expected);
}

#[test]
fn a_dry_run_on_the_fake_niri_passes_every_case() {
    let fake = built("rachi-fake-niri", "rachi-niri-bridge", &["testing"]);
    let bridge = built("rachi-niri-bridge", "rachi-niri-bridge", &[]);
    let output = Command::new(TOOL)
        .arg("--fake")
        .arg(fake)
        .env("RACHI_NIRI_BRIDGE", bridge)
        .output()
        .unwrap();
    let printed = String::from_utf8(output.stdout).unwrap();
    let results: Vec<Value> = printed
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(results.len(), CASES.len(), "{printed}");
    for result in &results {
        assert_eq!(result["status"], "passed", "{result}");
    }
    assert!(output.status.success(), "{printed}");
}

#[test]
fn a_skipped_case_is_told_and_does_not_fail_the_run() {
    let fake = built("rachi-fake-niri", "rachi-niri-bridge", &["testing"]);
    let bridge = built("rachi-niri-bridge", "rachi-niri-bridge", &[]);
    let skipped = CASES[0].0;
    let output = Command::new(TOOL)
        .arg("--fake")
        .arg(fake)
        .args(["--skip", skipped])
        .env("RACHI_NIRI_BRIDGE", bridge)
        .output()
        .unwrap();
    let printed = String::from_utf8(output.stdout).unwrap();
    let first: Value = serde_json::from_str(printed.lines().next().unwrap()).unwrap();
    assert_eq!(first["name"], skipped);
    assert_eq!(first["status"], "skipped");
    assert!(output.status.success());
}

#[test]
fn an_unknown_argument_is_a_usage_error() {
    let output = Command::new(TOOL).arg("--nope").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}
