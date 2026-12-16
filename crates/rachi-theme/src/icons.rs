//! The icon set of `Rachi.Ui` (D-003, 24.28): a directory with `set.json`, the licence and the SVG files of
//! the pinned upstream release, only the icons the interface uses. `load` checks every file against the
//! checksum the manifest pins; `qml` is the text of `qml/Rachi/Ui/IconSet.qml`. Nothing here reads the network.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::ThemeError;

const MANIFEST: &str = "set.json";
/// The colour the upstream files draw with; the component puts the colour of a role in its place.
pub const INK: &str = "currentColor";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub name: String,
    /// Mirrored when the layout is (24.28): arrows, chevrons.
    pub directional: bool,
    /// The SVG document on one line, without the comment of the upstream file.
    pub svg: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconSet {
    pub set: String,
    pub version: String,
    /// The icon drawn in place of a name the set does not have.
    pub missing: String,
    /// The first paragraph of the licence file: its name and the copyright line.
    pub notice: Vec<String>,
    pub icons: Vec<Icon>,
}

fn bad(key: &str, reason: &str) -> ThemeError {
    ThemeError::BadContract {
        key: key.to_owned(),
        reason: reason.to_owned(),
    }
}

fn text_at<'manifest>(manifest: &'manifest Value, key: &str) -> Result<&'manifest str, ThemeError> {
    key.split('.')
        .try_fold(manifest, |node, part| node.get(part))
        .and_then(Value::as_str)
        .ok_or_else(|| bad(key, "missing in the icon set manifest, or not a string"))
}

fn checked(dir: &Path, file: &str, key: &str, sha256: &str) -> Result<String, ThemeError> {
    let bytes = fs::read(dir.join(file)).map_err(|error| ThemeError::Unreadable {
        file: file.to_owned(),
        reason: error.to_string(),
    })?;
    let mut found = String::new();
    for byte in Sha256::digest(&bytes) {
        let _ = write!(found, "{byte:02x}");
    }
    if found != sha256 {
        return Err(bad(
            key,
            "the file is not the one the manifest pins (sha256)",
        ));
    }
    String::from_utf8(bytes).map_err(|_| bad(key, "the file is not UTF-8"))
}

/// One line of SVG: the document from `<svg` on, whitespace between and inside tags collapsed.
fn one_line(key: &str, text: &str) -> Result<String, ThemeError> {
    let start = text
        .find("<svg")
        .ok_or_else(|| bad(key, "no <svg element"))?;
    let words: Vec<&str> = text[start..].split_whitespace().collect();
    let line = words.join(" ").replace("> <", "><").replace(" >", ">");
    if !line.contains(INK) {
        return Err(bad(key, "the icon does not draw with currentColor"));
    }
    if line.contains('"') && (line.contains('\\') || line.contains('\'')) {
        return Err(bad(
            key,
            "a backslash or an apostrophe cannot be written into QML",
        ));
    }
    Ok(line)
}

/// Reads the set of `dir`, every file held against its pinned checksum.
pub fn load(dir: &Path) -> Result<IconSet, ThemeError> {
    let manifest =
        fs::read_to_string(dir.join(MANIFEST)).map_err(|error| ThemeError::Unreadable {
            file: MANIFEST.to_owned(),
            reason: error.to_string(),
        })?;
    let manifest: Value = serde_json::from_str(&manifest).map_err(|error| ThemeError::NotJson {
        file: MANIFEST.to_owned(),
        reason: error.to_string(),
    })?;
    for pinned in ["package", "source", "sha256"] {
        text_at(&manifest, pinned)?;
    }
    let licence = checked(
        dir,
        text_at(&manifest, "licence.file")?,
        "licence",
        text_at(&manifest, "licence.sha256")?,
    )?;
    let notice: Vec<String> = licence
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(2)
        .map(str::to_owned)
        .collect();
    let listed = manifest
        .get("icons")
        .and_then(Value::as_object)
        .ok_or_else(|| bad("icons", "missing in the icon set manifest"))?;
    let mut icons = Vec::new();
    for (name, entry) in listed {
        let key = format!("icons.{name}");
        let sha256 = entry
            .get("sha256")
            .and_then(Value::as_str)
            .ok_or_else(|| bad(&key, "no sha256"))?;
        let svg = checked(dir, &format!("{name}.svg"), &key, sha256)?;
        icons.push(Icon {
            name: name.clone(),
            directional: entry.get("directional").and_then(Value::as_bool) == Some(true),
            svg: one_line(&key, &svg)?,
        });
    }
    let missing = text_at(&manifest, "missing")?.to_owned();
    if !icons.iter().any(|icon| icon.name == missing) {
        return Err(bad("missing", "names an icon the set does not hold"));
    }
    Ok(IconSet {
        set: text_at(&manifest, "set")?.to_owned(),
        version: text_at(&manifest, "version")?.to_owned(),
        missing,
        notice,
        icons,
    })
}

/// The names of the SVG files in `dir` the manifest does not list: the set holds only what is used.
pub fn unlisted(dir: &Path, set: &IconSet) -> Result<Vec<String>, ThemeError> {
    let entries = fs::read_dir(dir).map_err(|error| ThemeError::Unreadable {
        file: dir.display().to_string(),
        reason: error.to_string(),
    })?;
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter_map(|file| file.strip_suffix(".svg").map(str::to_owned))
        .filter(|name| !set.icons.iter().any(|icon| icon.name == *name))
        .collect();
    found.sort();
    Ok(found)
}

/// The text of `qml/Rachi/Ui/IconSet.qml`.
pub fn qml(set: &IconSet) -> String {
    let mut text = String::from("pragma Singleton\nimport QtQuick\n\n");
    let _ = writeln!(
        text,
        "// The icon set of Rachi.Ui (24.28, D-003): {} {}, only the icons the interface uses.",
        set.set, set.version
    );
    let _ = writeln!(text, "// {}.", set.notice.join(". "));
    text.push_str("// The whole licence text is design/icons/lucide/LICENSE of the repository and goes into every package with this file.\n");
    text.push_str("// Generated from design/icons by crates/rachi-theme (see its README); do not edit by hand.\n");
    text.push_str("QtObject {\n");
    let _ = writeln!(
        text,
        "    readonly property string version: (\"{}\")",
        set.version
    );
    let _ = writeln!(
        text,
        "    readonly property string missing: (\"{}\")",
        set.missing
    );
    let _ = writeln!(text, "    readonly property string ink: (\"{INK}\")");
    text.push_str("    readonly property var documents: ({\n");
    for icon in &set.icons {
        let _ = writeln!(text, "        \"{}\": '{}',", icon.name, icon.svg);
    }
    text.push_str("    })\n    readonly property var directional: ({\n");
    for icon in set.icons.iter().filter(|icon| icon.directional) {
        let _ = writeln!(text, "        \"{}\": true,", icon.name);
    }
    text.push_str("    })\n}\n");
    text
}
