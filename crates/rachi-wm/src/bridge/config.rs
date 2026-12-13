//! The kdl of what M8 owns in niri's configuration: gaps, borders, the
//! default layout mode and the three mode chords. Made here, in the MIT
//! client; the bridge only validates and reloads it (ADR-0062).
//!
//! The file is a fragment of the whole configuration: it holds nothing else
//! (outputs, input, the window rules of the user are not M8's here).

use std::collections::BTreeMap;
use std::fmt::Write;

use rachi_agent::AgentError;
use rachi_caps::{CapSet, wm};
use serde::Deserialize;

use crate::compositor::Result;
use crate::setup::{GeneratedConfig, WmToml};

/// The name of the generated file, relative to the configuration directory.
pub const CONFIG_FILE: &str = "rachi-wm.kdl";

/// The program the chords run, and its words before the mode.
const LAYOUT_COMMAND: [&str; 3] = ["rachi", "layout", "set"];

/// The chord of each layout mode. These are the defaults of spec 04.2
/// (`Mod+Alt+S/T/F`); the owner has not confirmed them yet (M8 owner
/// question 2), so this is the one place to change them.
pub const MODE_CHORDS: [(&str, &str); 3] = [
    ("Mod+Alt+S", "scrolling"),
    ("Mod+Alt+T", "tiling"),
    ("Mod+Alt+F", "floating"),
];

/// The mode of a workspace that `layouts.toml` does not name.
const DEFAULT_MODE: &str = "scrolling";

/// The keys of `wm.toml` this generator reads; everything else in the file
/// (hotkeys, window rules, `[niri]`) is the business of other generators.
#[derive(Debug, Default, Deserialize)]
struct WmKeys {
    gaps: Option<u32>,
    borders: Option<u32>,
    #[serde(default)]
    blur: bool,
}

#[derive(Debug, Default, Deserialize)]
struct LayoutKeys {
    default: Option<String>,
}

/// The kdl for `source`; `caps` are those of the compositor, and an option
/// whose cap is missing is refused with code 6, not dropped.
pub fn generate(source: &WmToml, caps: &CapSet, module: &str) -> Result<GeneratedConfig> {
    let keys: WmKeys = parse("wm.toml", &source.text)?;
    let layouts: LayoutKeys = parse("layouts.toml", &source.layouts)?;
    if keys.blur {
        caps.require(wm::BLUR_LAYER, module)?;
    }
    let mode = layouts.default.as_deref().unwrap_or(DEFAULT_MODE);
    let mode = MODE_CHORDS
        .iter()
        .map(|(_, name)| *name)
        .find(|name| *name == mode)
        .ok_or_else(|| {
            AgentError::invalid_input(format!("layouts.toml: default = {mode:?} is not a mode"))
        })?;
    let text = kdl(&keys, mode);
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

fn kdl(keys: &WmKeys, mode: &str) -> String {
    let mut text =
        String::from("// Made by rachi-wm from wm.toml and layouts.toml; edits are lost.\n");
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
    if mode == "floating" {
        text.push_str("window-rule {\n    open-floating true\n}\n");
    }
    text.push_str("binds {\n");
    for (chord, name) in MODE_CHORDS {
        let command = LAYOUT_COMMAND
            .iter()
            .copied()
            .chain([name])
            .map(|word| format!("\"{word}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(text, "    {chord} {{ spawn {command}; }}");
    }
    text.push_str("}\n");
    text
}
