//! The kdl of what the universal `wm.toml` owns in niri's configuration: the
//! input, gaps, borders, the default layout mode and the binds (ADR-0068).
//! Made here, in the MIT client; the bridge only validates and reloads it
//! (ADR-0062).
//!
//! The file is a fragment of the whole configuration: it holds nothing else
//! (outputs, the window rules of the user are not its business). The keyboard
//! layouts and the touchpad are the one `input` the generator makes (`xkb.rs`).

use std::collections::BTreeMap;
use std::fmt::Write;

use rachi_agent::AgentError;
use rachi_caps::{CapSet, wm};
use rachi_config::{Touchpad, Wm};

use super::{binds, xkb};
use crate::compositor::Result;
use crate::layout::LayoutsToml;
use crate::model::LayoutMode;
use crate::setup::{GeneratedConfig, ShellEffects, WmToml};

/// The name of the generated file, relative to the configuration directory.
pub const CONFIG_FILE: &str = "rachi-wm.kdl";

/// The layer namespace of the shell (`WlrLayershell.namespace` in `apps/rachi-shell/shell.qml`);
/// a test keeps the two equal.
pub const SHELL_NAMESPACE: &str = "rachi-shell";

/// The kdl for `source`; `caps` are those of the compositor, and an option
/// whose cap is missing is refused with code 6, not dropped.
pub fn generate(source: &WmToml, caps: &CapSet, module: &str) -> Result<GeneratedConfig> {
    let wm = Wm::layered(&source.text)
        .map_err(|message| AgentError::invalid_input(format!("wm.toml: {message}")))?;
    let layouts = LayoutsToml::parse_valid(&source.layouts, caps, module)?;
    if wm.blur {
        caps.require(wm::BLUR_LAYER, module)?;
    }
    let binds = wm
        .binds()
        .map_err(|message| AgentError::invalid_input(format!("wm.toml: {message}")))?;
    let text = kdl(
        &wm,
        layouts.default_mode(),
        &xkb::keyboard(&source.input)?,
        &binds::block(&binds)?,
        source.effects,
    );
    Ok(GeneratedConfig {
        files: BTreeMap::from([(CONFIG_FILE.to_owned(), text)]),
    })
}

fn input_block(keyboard: &str, touchpad: &Touchpad) -> String {
    let mut flags = String::new();
    if touchpad.tap {
        flags.push_str("        tap\n");
    }
    if touchpad.natural_scroll {
        flags.push_str("        natural-scroll\n");
    }
    let mut text = String::from(keyboard);
    if !flags.is_empty() {
        let _ = write!(text, "    touchpad {{\n{flags}    }}\n");
    }
    if text.is_empty() {
        return text;
    }
    format!("input {{\n{text}}}\n")
}

fn kdl(wm: &Wm, mode: LayoutMode, keyboard: &str, binds: &str, effects: ShellEffects) -> String {
    let mut text =
        String::from("// Made by rachi-wm from wm.toml and layouts.toml; edits are lost.\n");
    text.push_str(&input_block(keyboard, &wm.input.touchpad));
    text.push_str("hotkey-overlay {\n    skip-at-startup\n}\n");
    if wm.gaps.is_some() || wm.borders.is_some() {
        text.push_str("layout {\n");
        if let Some(gaps) = wm.gaps {
            let _ = writeln!(text, "    gaps {gaps}");
        }
        match wm.borders {
            Some(0) => text.push_str("    border {\n        off\n    }\n"),
            Some(width) => {
                let _ = writeln!(text, "    border {{\n        width {width}\n    }}");
            }
            None => {}
        }
        text.push_str("}\n");
    }
    if mode == LayoutMode::Floating {
        text.push_str("window-rule {\n    open-floating true\n}\n");
    }
    if effects == ShellEffects::Full {
        let _ = write!(
            text,
            "layer-rule {{\n    match namespace=\"^{SHELL_NAMESPACE}$\"\n    background-effect {{\n        blur true\n    }}\n}}\n"
        );
    }
    text.push_str(binds);
    text
}
