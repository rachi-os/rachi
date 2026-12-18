//! The niri config of `BridgeCompositor`: the kdl it makes, what it refuses,
//! and validate and reload against a fake bridge. No niri, no host file.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::thread::{self, JoinHandle};

use rachi_agent::ExitCode;
use rachi_wm::bridge::protocol::{Method, Request, ValidateConfigParams};
use rachi_wm::bridge::{BridgeCompositor, CONFIG_FILE, SHELL_NAMESPACE};
use rachi_wm::{Compositor, IssueLevel, ShellEffects, UserLayout, UserLayouts, WmToml, adapter};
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
        ..Default::default()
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
fn niri_kdl_of_empty_files_is_the_default_config() {
    insta::assert_snapshot!(generated("", ""));
}

#[test]
fn the_empty_files_make_the_default_binds() {
    let text = generated("", "");
    for line in [
        "    Mod+Return hotkey-overlay-title=\"Open a terminal\" { spawn \"alacritty\"; }",
        "    Mod+Q repeat=false { close-window; }",
        "    Mod+Alt+Shift+1 { move-window-to-workspace 1 focus=false; }",
        "    Mod+WheelScrollDown cooldown-ms=150 { focus-workspace-down; }",
        "    Mod+Alt+F { spawn \"rachi\" \"layout\" \"set\" \"floating\"; }",
        "touchpad {",
        "skip-at-startup",
    ] {
        assert!(text.contains(line), "missing: {line}\n{text}");
    }
    assert_eq!(text.matches("input {").count(), 1);
}

#[test]
fn a_bind_turned_off_leaves_the_line_out() {
    let text = generated("[bind.\"Super+Q\"]\noff = true\n", "");
    assert!(!text.contains("Mod+Q "));
    assert!(text.contains("Mod+Return"));
}

#[test]
fn a_touchpad_flag_turned_off_leaves_its_word_out() {
    let text = generated("[input.touchpad]\ntap = false\n", "");
    assert!(text.contains("touchpad {"));
    assert!(text.contains("natural-scroll"));
    assert!(!text.contains("tap"));
}

#[test]
fn a_quote_in_a_command_word_is_escaped() {
    let text = generated(
        "[bind.\"Super+Alt+Q\"]\ncommand = [\"say\", \"a \\\"b\\\" c\\\\\"]\n",
        "",
    );
    assert!(
        text.contains("    Mod+Alt+Q { spawn \"say\" \"a \\\"b\\\" c\\\\\"; }"),
        "{text}"
    );
}

#[test]
fn a_control_character_in_a_command_word_is_refused() {
    let (compositor, _bridge) = fake_bridge(json!(null));
    let error = compositor
        .generate_config(&source(
            "[bind.\"Super+Alt+Q\"]\ncommand = [\"say\", \"a\\nb\"]\n",
            "",
        ))
        .unwrap_err();
    assert_eq!(error.id(), "input.invalid");
}

#[test]
fn the_adapter_of_niri_makes_the_same_text() {
    let niri = adapter("niri").unwrap();
    assert_eq!(niri.id, "niri");
    assert_eq!(niri.entry, CONFIG_FILE);
    let made = (niri.generate)(&source("gaps = 4\n", ""), &(niri.caps)(), "wm.niri").unwrap();
    assert_eq!(made.files[CONFIG_FILE], generated("gaps = 4\n", ""));
    assert!(adapter("sway").is_none());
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

fn with_layouts(layouts: &[(&str, Option<&str>)], options: &[&str]) -> WmToml {
    WmToml {
        input: UserLayouts {
            layouts: layouts
                .iter()
                .map(|(name, variant)| UserLayout {
                    name: (*name).into(),
                    variant: variant.map(Into::into),
                })
                .collect(),
            options: options.iter().map(|option| (*option).into()).collect(),
        },
        ..Default::default()
    }
}

fn generated_from(source: &WmToml) -> Result<String, rachi_agent::AgentError> {
    let (compositor, _bridge) = fake_bridge(json!(null));
    compositor
        .generate_config(source)
        .map(|config| config.files[CONFIG_FILE].clone())
}

#[test]
fn layout_order_to_xkb_snapshot() {
    insta::assert_snapshot!(
        generated_from(&with_layouts(
            &[("us", None), ("ru", Some("phonetic")), ("de", None)],
            &["caps:escape", "compose:ralt"],
        ))
        .unwrap()
    );
}

#[test]
fn variants_are_left_out_when_no_layout_has_one() {
    let text = generated_from(&with_layouts(&[("us", None), ("ru", None)], &[])).unwrap();
    assert!(text.contains("layout \"us,ru\""));
    assert!(!text.contains("variant"));
    assert!(!text.contains("options"));
}

#[test]
fn no_layouts_means_no_xkb_block() {
    let text = generated_from(&with_layouts(&[], &["caps:escape"])).unwrap();
    assert!(!text.contains("xkb"));
}

#[test]
fn niri_never_switches_layouts_on_its_own() {
    let error = generated_from(&with_layouts(
        &[("us", None), ("ru", None)],
        &["grp:alt_shift_toggle"],
    ))
    .unwrap_err();
    assert_eq!(error.code(), ExitCode::InvalidInput);
    assert!(error.message().contains("grp:alt_shift_toggle"));
    assert!(error.message().contains("rachi-inputd"));
}

#[test]
fn a_name_that_could_break_the_kdl_is_refused() {
    let error = generated_from(&with_layouts(&[("us\" } evil {", None)], &[])).unwrap_err();
    assert_eq!(error.code(), ExitCode::InvalidInput);
}

fn with_effects(effects: ShellEffects) -> String {
    generated_from(&WmToml {
        effects,
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn blur_rule_only_at_full() {
    insta::assert_snapshot!(
        "blur_rule_only_at_full",
        [
            ShellEffects::None,
            ShellEffects::Reduced,
            ShellEffects::Full
        ]
        .map(|level| format!("== {level:?}\n{}", with_effects(level)))
        .join("\n")
    );
    assert!(!generated("", "").contains("layer-rule"));
}

#[test]
fn the_blur_rule_names_the_namespace_of_shell_qml() {
    let qml = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/rachi-shell/shell.qml"),
    )
    .unwrap();
    assert!(qml.contains(&format!("namespace: \"{SHELL_NAMESPACE}\"")));
}
