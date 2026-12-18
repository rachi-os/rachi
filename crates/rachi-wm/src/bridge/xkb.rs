//! The `keyboard { xkb { ... } }` part of niri's `input` block, made from the user's layout list.
//!
//! The order of the list is the order of switching. Switching itself is done by `rachi-inputd`
//! (19.2: `Alt+Shift` in any order, per keyboard), so no option that makes niri switch on its own
//! (`grp:*`) is let through: both would fire on one chord.

use std::fmt::Write;

use rachi_agent::AgentError;

use crate::compositor::Result;
use crate::setup::UserLayouts;

const SWITCHING_GROUP: &str = "grp:";

/// The part, indented for the `input` block, or nothing when the user's list is empty.
pub fn keyboard(input: &UserLayouts) -> Result<String> {
    if input.layouts.is_empty() {
        return Ok(String::new());
    }
    for layout in &input.layouts {
        word("layout", &layout.name)?;
        if let Some(variant) = &layout.variant {
            word("variant", variant)?;
        }
    }
    for option in &input.options {
        word("option", option)?;
        if option.starts_with(SWITCHING_GROUP) {
            return Err(AgentError::invalid_input(format!(
                "the xkb option {option} would make niri switch layouts by itself; \
                 switching is done by rachi-inputd"
            ))
            .detail("argument", "options"));
        }
    }
    let names: Vec<&str> = input
        .layouts
        .iter()
        .map(|layout| layout.name.as_str())
        .collect();
    let variants: Vec<&str> = input
        .layouts
        .iter()
        .map(|layout| layout.variant.as_deref().unwrap_or(""))
        .collect();
    let mut text = String::from("    keyboard {\n        xkb {\n");
    let _ = writeln!(text, "            layout \"{}\"", names.join(","));
    if variants.iter().any(|variant| !variant.is_empty()) {
        let _ = writeln!(text, "            variant \"{}\"", variants.join(","));
    }
    if !input.options.is_empty() {
        let _ = writeln!(text, "            options \"{}\"", input.options.join(","));
    }
    text.push_str("        }\n    }\n");
    Ok(text)
}

/// A name goes between quotes of a kdl string and between commas of a list: letters, digits and
/// `_ - :` only (`:` joins the two parts of an option).
fn word(what: &str, value: &str) -> Result<()> {
    let plain = !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b':'));
    if plain {
        return Ok(());
    }
    Err(
        AgentError::invalid_input(format!("{value:?} is not an xkb {what} name"))
            .detail("argument", what),
    )
}
