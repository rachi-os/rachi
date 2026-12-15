//! The kdl of what M8 owns in niri's configuration: gaps, borders, the
//! default layout mode and the three mode chords. Made here, in the MIT
//! client; the bridge only validates and reloads it (ADR-0062).
//!
//! The file is a fragment of the whole configuration: it holds nothing else
//! (outputs, the window rules of the user are not M8's here). The keyboard layouts are the one
//! `input` the generator makes, from the user's list (`xkb.rs`).

use std::collections::BTreeMap;
use std::fmt::Write;

use rachi_agent::AgentError;
use rachi_caps::{CapSet, wm};
use schemars::JsonSchema;
use serde::Deserialize;

use super::xkb;
use crate::compositor::Result;
use crate::layout::LayoutsToml;
use crate::model::LayoutMode;
use crate::setup::{GeneratedConfig, ShellEffects, WmToml};

/// The name of the generated file, relative to the configuration directory.
pub const CONFIG_FILE: &str = "rachi-wm.kdl";

/// The layer namespace of the shell (`WlrLayershell.namespace` in `apps/rachi-shell/shell.qml`);
/// a test keeps the two equal.
pub const SHELL_NAMESPACE: &str = "rachi-shell";

/// The program the chords run, and its words before the mode.
const LAYOUT_COMMAND: [&str; 3] = ["rachi", "layout", "set"];

/// The chord that goes to the next mode in the cycle (`rachi layout next`).
pub const NEXT_CHORD: (&str, [&str; 3]) = ("Mod+Alt+L", ["rachi", "layout", "next"]);

/// The chord of each layout mode: the defaults of spec 04.2 (`Mod+Alt+S/T/F`).
pub const MODE_CHORDS: [(&str, &str); 3] = [
    ("Mod+Alt+S", "scrolling"),
    ("Mod+Alt+T", "tiling"),
    ("Mod+Alt+F", "floating"),
];

/// The keys of `wm.toml` this generator reads; everything else in the file
/// (hotkeys, window rules, `[niri]`) is the business of other generators.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct WmKeys {
    /// The gap between windows, in logical pixels.
    pub gaps: Option<u32>,
    /// The width of the window border, in logical pixels.
    pub borders: Option<u32>,
    /// Blur layer-shell surfaces; refused with code 6 where the compositor cannot.
    #[serde(default)]
    pub blur: bool,
}

/// The kdl for `source`; `caps` are those of the compositor, and an option
/// whose cap is missing is refused with code 6, not dropped.
pub fn generate(source: &WmToml, caps: &CapSet, module: &str) -> Result<GeneratedConfig> {
    let keys: WmKeys = parse("wm.toml", &source.text)?;
    let layouts = LayoutsToml::parse_valid(&source.layouts, caps, module)?;
    if keys.blur {
        caps.require(wm::BLUR_LAYER, module)?;
    }
    let text = kdl(
        &keys,
        layouts.default_mode(),
        &xkb::block(&source.input)?,
        source.effects,
    );
    Ok(GeneratedConfig {
        files: BTreeMap::from([(CONFIG_FILE.to_owned(), text)]),
    })
}

fn parse<Keys: for<'de> Deserialize<'de> + Default>(name: &str, text: &str) -> Result<Keys> {
    if text.trim().is_empty() {
        return Ok(Keys::default());
    }
    toml::from_str(text).map_err(|cause| AgentError::invalid_input(format!("{name}: {cause}")))
}

fn bind<'word>(text: &mut String, chord: &str, words: impl IntoIterator<Item = &'word str>) {
    let command = words
        .into_iter()
        .map(|word| format!("\"{word}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let _ = writeln!(text, "    {chord} {{ spawn {command}; }}");
}

fn kdl(keys: &WmKeys, mode: LayoutMode, input: &str, effects: ShellEffects) -> String {
    let mut text =
        String::from("// Made by rachi-wm from wm.toml and layouts.toml; edits are lost.\n");
    text.push_str(input);
    if keys.gaps.is_some() || keys.borders.is_some() {
        text.push_str("layout {\n");
        if let Some(gaps) = keys.gaps {
            let _ = writeln!(text, "    gaps {gaps}");
        }
        match keys.borders {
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
    text.push_str("binds {\n");
    for (chord, name) in MODE_CHORDS {
        bind(
            &mut text,
            chord,
            LAYOUT_COMMAND.iter().copied().chain([name]),
        );
    }
    bind(&mut text, NEXT_CHORD.0, NEXT_CHORD.1);
    text.push_str("}\n");
    text
}
