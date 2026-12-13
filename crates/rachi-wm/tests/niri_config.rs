//! The niri config of `BridgeCompositor`: the kdl it makes, what it refuses,
//! and validate and reload against a fake bridge. No niri, no host file.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::thread::{self, JoinHandle};

use rachi_agent::ExitCode;
use rachi_wm::bridge::protocol::{Method, Request, ValidateConfigParams};
use rachi_wm::bridge::{BridgeCompositor, CONFIG_FILE, MODE_CHORDS, NEXT_CHORD};
use rachi_wm::{Compositor, IssueLevel, WmToml};
use serde_json::{Value, json};

struct Writer(UnixStream);

impl Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _ = self.0.shutdown(std::net::Shutdown::Write);
    }
}

/// A bridge that answers each request with `result` and returns what it was asked.
fn fake_bridge(result: Value) -> (BridgeCompositor, JoinHandle<Vec<Request>>) {
    let (client, server) = UnixStream::pair().unwrap();
    let handle = thread::spawn(move || {
        let mut asked = Vec::new();
        let mut writer = server.try_clone().unwrap();
        for line in BufReader::new(server).lines() {
            let request: Request = serde_json::from_str(&line.unwrap()).unwrap();
            writeln!(
                writer,
                "{}",
                json!({"id": request.id, "result": result.clone()})
            )
            .unwrap();
            asked.push(request);
        }
        asked
    });
    let reader = BufReader::new(client.try_clone().unwrap());
    (
        BridgeCompositor::over(Box::new(reader), Box::new(Writer(client))),
        handle,
    )
}

fn source(text: &str, layouts: &str) -> WmToml {
    WmToml {
        text: text.into(),
        layouts: layouts.into(),
    }
}

fn generated(text: &str, layouts: &str) -> String {
    let (compositor, _bridge) = fake_bridge(json!(null));
    compositor
        .generate_config(&source(text, layouts))
        .unwrap()
        .files[CONFIG_FILE]
        .clone()
}

#[test]
fn niri_kdl_for_gaps_borders_and_chords() {
    insta::assert_snapshot!(generated(
        "gaps = 8\nborders = 2\n",
        "default = \"tiling\"\n"
    ));
}

#[test]
fn niri_kdl_for_a_floating_default_and_no_borders() {
    insta::assert_snapshot!(generated("borders = 0\n", "default = \"floating\"\n"));
}

#[test]
fn niri_kdl_of_empty_files_has_only_the_chords() {
    insta::assert_snapshot!(generated("", ""));
}

#[test]
fn the_mode_chords_are_the_spec_defaults() {
    assert_eq!(
        MODE_CHORDS,
        [
            ("Mod+Alt+S", "scrolling"),
            ("Mod+Alt+T", "tiling"),
            ("Mod+Alt+F", "floating"),
        ]
    );
    assert_eq!(NEXT_CHORD, ("Mod+Alt+L", ["rachi", "layout", "next"]));
}

#[test]
fn blur_without_the_cap_is_code_6() {
    let (compositor, bridge) = fake_bridge(json!(null));
    let error = compositor
        .generate_config(&source("blur = true\n", ""))
        .unwrap_err();
    assert_eq!(error.id(), "module.unsupported");
    assert_eq!(error.code(), ExitCode::Unsupported);
    drop(compositor);
    assert!(bridge.join().unwrap().is_empty());
}

#[test]
fn an_unknown_default_mode_or_bad_toml_is_invalid_input() {
    let (compositor, _bridge) = fake_bridge(json!(null));
    for (text, layouts) in [
        ("", "default = \"dwindle\""),
        ("gaps = [", ""),
        ("gaps = -1", ""),
    ] {
        let error = compositor
            .generate_config(&source(text, layouts))
            .unwrap_err();
        assert_eq!(error.id(), "input.invalid", "{text} {layouts}");
    }
}

#[test]
fn validate_sends_the_files_and_returns_the_issues_of_the_bridge() {
    let (compositor, bridge) = fake_bridge(json!([{"level": "error", "message": "bad node"}]));
    let config = compositor.generate_config(&source("gaps = 4", "")).unwrap();
    let issues = compositor.validate_config(&config).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].level, IssueLevel::Error);
    assert_eq!(issues[0].message, "bad node");
    drop(compositor);
    let asked = bridge.join().unwrap();
    assert_eq!(asked[0].method, Method::ValidateConfig);
    let params: ValidateConfigParams = asked[0].decode_params().unwrap();
    assert_eq!(params.entry, CONFIG_FILE);
    assert_eq!(params.files, config.files);
}

#[test]
fn reload_asks_the_bridge_to_reload() {
    let (compositor, bridge) = fake_bridge(json!(true));
    compositor.reload().unwrap();
    drop(compositor);
    let asked = bridge.join().unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, Method::Reload);
}
