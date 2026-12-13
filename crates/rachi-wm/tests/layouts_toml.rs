//! `layouts.toml`: what the validator accepts and what it refuses (04.2).

use rachi_agent::ExitCode;
use rachi_caps::{CapSet, wm};
use rachi_wm::layout::LayoutsToml;
use rachi_wm::{LayoutMode, TilingVariant};

const MODULE: &str = "wm.test";

fn caps() -> CapSet {
    [wm::LAYOUT_SCROLLING, wm::LAYOUT_TILING, wm::LAYOUT_FLOATING]
        .into_iter()
        .collect()
}

fn code_of(text: &str, caps: &CapSet) -> ExitCode {
    LayoutsToml::parse_valid(text, caps, MODULE)
        .expect_err("must be refused")
        .code()
}

#[test]
fn layouts_toml_spec_example_is_accepted() {
    let text = r#"
default = "scrolling"

[[workspace]]
name = "code"
mode = "tiling"
master_ratio = 0.6
variant = "master-stack"

[[workspace]]
index = 4
output = "HDMI-A-1"
mode = "floating"
"#;
    let parsed = LayoutsToml::parse_valid(text, &caps(), MODULE).unwrap();
    assert_eq!(parsed.default_mode(), LayoutMode::Scrolling);
    assert_eq!(parsed.workspace.len(), 2);
    assert_eq!(
        parsed.workspace[0].variant,
        Some(TilingVariant::MasterStack)
    );
}

#[test]
fn layouts_toml_empty_means_scrolling() {
    let parsed = LayoutsToml::parse_valid("", &caps(), MODULE).unwrap();
    assert_eq!(parsed.default_mode(), LayoutMode::Scrolling);
}

#[test]
fn layouts_toml_dwindle_without_cap_is_refused() {
    let text = "[[workspace]]\nname = \"a\"\nmode = \"tiling\"\nvariant = \"dwindle\"\n";
    assert_eq!(code_of(text, &caps()), ExitCode::Unsupported);
    let with_cap: CapSet = [wm::LAYOUT_TILING, wm::LAYOUT_DWINDLE]
        .into_iter()
        .collect();
    assert!(LayoutsToml::parse_valid(text, &with_cap, MODULE).is_ok());
}

#[test]
fn layouts_toml_bad_ratio_is_input_invalid() {
    for ratio in ["0.0", "1.0", "-0.5", "1.5"] {
        let text =
            format!("[[workspace]]\nname = \"a\"\nmode = \"tiling\"\nmaster_ratio = {ratio}\n");
        assert_eq!(code_of(&text, &caps()), ExitCode::InvalidInput, "{ratio}");
    }
}

#[test]
fn layouts_toml_unknown_mode_is_input_invalid() {
    assert_eq!(
        code_of("default = \"dwindle\"\n", &caps()),
        ExitCode::InvalidInput
    );
    let text = "[[workspace]]\nname = \"a\"\nmode = \"grid\"\n";
    assert_eq!(code_of(text, &caps()), ExitCode::InvalidInput);
}

#[test]
fn layouts_toml_workspace_without_selector_is_input_invalid() {
    assert_eq!(
        code_of("[[workspace]]\nmode = \"floating\"\n", &caps()),
        ExitCode::InvalidInput
    );
}
