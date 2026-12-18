//! `rachi sys watch` through the binary, over a tree of the test: the kernel's files are fixtures under
//! `--root`, so no line says anything of the machine the test runs on.

mod common;

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdout, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use common::{ROOT_UID, Sandbox};
use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_error;
use serde_json::{Value, json};

const STAT_EARLIER: &str =
    include_str!("../../../crates/rachi-sysmon-core/tests/fixtures/stat-earlier");
const STAT_LATER: &str =
    include_str!("../../../crates/rachi-sysmon-core/tests/fixtures/stat-later");
const MEMINFO: &str = include_str!("../../../crates/rachi-sysmon-core/tests/fixtures/meminfo");
const NET_EARLIER: &str =
    include_str!("../../../crates/rachi-sysmon-core/tests/fixtures/net-dev-earlier");
const NET_LATER: &str =
    include_str!("../../../crates/rachi-sysmon-core/tests/fixtures/net-dev-later");

const FAST: &str = "40";
const PATIENCE: Duration = Duration::from_secs(10);

/// A machine with one network device, a bridge, a processor sensor and a hotter disk.
fn machine() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.put("proc/stat", STAT_EARLIER);
    sandbox.put("proc/meminfo", MEMINFO);
    sandbox.put("proc/net/dev", NET_EARLIER);
    sandbox.put("sys/class/net/wlan0/device/uevent", "");
    sandbox.put("sys/class/net/docker0/mtu", "1500\n");
    sandbox.put("sys/class/net/lo/mtu", "65536\n");
    sandbox.put("sys/class/hwmon/hwmon0/name", "nvme\n");
    sandbox.put("sys/class/hwmon/hwmon0/temp1_input", "61000\n");
    sandbox.put("sys/class/hwmon/hwmon1/name", "k10temp\n");
    sandbox.put("sys/class/hwmon/hwmon1/temp1_input", "47250\n");
    sandbox.put("sys/class/thermal/thermal_zone0/temp", "70000\n");
    sandbox
}

/// Replaces a file in one step, so the command never reads half of it.
fn replace(sandbox: &Sandbox, relative: &str, content: &str) {
    let staged = format!("{relative}.next");
    sandbox.put(&staged, content);
    fs::rename(sandbox.root().join(staged), sandbox.root().join(relative)).unwrap();
}

struct Stream {
    child: Child,
    lines: Option<BufReader<ChildStdout>>,
}

impl Stream {
    fn start(sandbox: &Sandbox, arguments: &[&str]) -> Self {
        let mut child = sandbox
            .command(ROOT_UID, &["sys", "watch", "--json"])
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = child.stdout.take().map(BufReader::new);
        Self { child, lines }
    }

    fn line(&mut self) -> Option<Value> {
        let mut line = String::new();
        let read = self.lines.as_mut()?.read_line(&mut line).unwrap();
        (read > 0).then(|| serde_json::from_str(&line).unwrap())
    }

    /// The reader goes away; the code the command ends with, if it ends in time.
    fn leave(&mut self) -> Option<i32> {
        self.lines = None;
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_line_says_the_memory_and_the_temperature_and_what_did_not_move() {
    let sandbox = machine();
    let mut stream = Stream::start(&sandbox, &["--interval-ms", FAST, "--count", "1"]);
    assert_eq!(
        stream.line(),
        Some(json!({
            "load": null,
            "memory": {"used": 10_066_329_600_u64, "total": 33_554_432_000_u64},
            "temperature": 47.3,
            "network": {"down": 0, "up": 0},
        }))
    );
    assert_eq!(stream.line(), None);
    assert_eq!(stream.leave(), Some(0));
}

#[test]
fn the_load_and_the_rate_follow_the_counters_of_the_device() {
    let sandbox = machine();
    let mut stream = Stream::start(&sandbox, &["--interval-ms", "200"]);
    assert_eq!(stream.line().unwrap()["load"], Value::Null);
    replace(&sandbox, "proc/stat", STAT_LATER);
    replace(&sandbox, "proc/net/dev", NET_LATER);
    // The two files are replaced one after the other, so a tick may fall between them: the load and the
    // rate are each looked for in the lines that follow.
    let after: Vec<Value> = (0..6).filter_map(|_| stream.line()).collect();
    let load = after.iter().find(|line| !line["load"].is_null());
    assert_eq!(
        load.map(|line| &line["load"]),
        Some(&json!(12.2)),
        "{after:?}"
    );
    let rate = after
        .iter()
        .map(|line| &line["network"])
        .find(|network| network["up"].as_u64() > Some(0))
        .expect("a line after the counters of the device moved");
    let down = rate["down"].as_u64().unwrap();
    let up = rate["up"].as_u64().unwrap();
    assert_eq!((down + up / 2) / up, 8, "the bridge is not counted: {rate}");
}

#[test]
fn count_ends_the_stream_after_that_many_lines() {
    let sandbox = machine();
    let output = sandbox
        .command(ROOT_UID, &["sys", "watch", "--json", "--interval-ms", FAST])
        .args(["--count", "3"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 3, "{text}");
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
}

#[test]
fn the_command_ends_when_its_reader_goes() {
    let sandbox = machine();
    let mut stream = Stream::start(&sandbox, &["--interval-ms", FAST]);
    assert!(stream.line().is_some());
    assert!(stream.line().is_some());
    assert_eq!(stream.leave(), Some(0), "the command outlived its reader");
}

#[test]
fn a_tree_without_the_files_gives_nulls_not_an_error() {
    let sandbox = Sandbox::new();
    let mut stream = Stream::start(&sandbox, &["--interval-ms", FAST, "--count", "1"]);
    assert_eq!(
        stream.line(),
        Some(json!({"load": null, "memory": null, "temperature": null, "network": null}))
    );
    assert_eq!(stream.leave(), Some(0));
}

#[test]
fn without_json_a_line_is_text() {
    let sandbox = machine();
    let output = sandbox
        .command(ROOT_UID, &["sys", "watch", "--interval-ms", FAST])
        .args(["--count", "1"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "load - memory 10066329600/33554432000 B temperature 47.3 C network down 0 B/s up 0 B/s\n"
    );
}

#[test]
fn an_interval_or_a_count_that_cannot_be_is_refused() {
    let sandbox = machine();
    for arguments in [
        &["--interval-ms", "5"][..],
        &["--interval-ms", "soon"],
        &["--count", "0"],
    ] {
        let output = sandbox
            .command(ROOT_UID, &["sys", "watch", "--json"])
            .args(arguments)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(i32::from(ExitCode::InvalidInput.as_u8()))
        );
        assert_json_error(&output, &common::catalog(), "input.invalid");
    }
}
