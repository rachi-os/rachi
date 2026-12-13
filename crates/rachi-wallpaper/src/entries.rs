//! The inbox entries (`local/inbox/<source>/<name>/meta.json`): read, find, write, and the `list` output.

use std::fs;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use crate::files::{read_json_lenient, write_json_atomic};
use crate::object_store::{ObjectPaths, inbox_dir, object_paths};

const DEFAULT_EXT: &str = "jpg";
pub const LIST_KEYS: [&str; 9] = [
    "source", "name", "slug", "title", "author", "licence", "width", "height", "sha256",
];

/// An entry as its `meta.json` says, plus `dir` (its folder) and `_unnamed` (true when the folder name stands in).
pub type Entry = Map<String, Value>;

pub fn entry_dir(root: &Path, source: &str, name: &str) -> PathBuf {
    inbox_dir(root).join(source).join(name)
}

/// The text of a string field; a number or another type reads as absent.
pub fn text_of<'a>(entry: &'a Entry, key: &str) -> Option<&'a str> {
    entry.get(key).and_then(Value::as_str)
}

/// The text of a string field that is not empty.
pub fn filled<'a>(entry: &'a Entry, key: &str) -> Option<&'a str> {
    text_of(entry, key).filter(|text| !text.is_empty())
}

fn sorted_dirs(folder: &Path) -> Vec<PathBuf> {
    let Ok(reader) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = reader
        .filter_map(|child| child.ok())
        .map(|child| child.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}

fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Every entry of the inbox in path order; a `meta.json` that is not a JSON object is skipped.
pub fn list_entries(root: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    for source in sorted_dirs(&inbox_dir(root)) {
        for folder in sorted_dirs(&source) {
            let Some(Value::Object(mut meta)) = read_json_lenient(&folder.join("meta.json")) else {
                continue;
            };
            meta.insert("dir".into(), json!(folder.display().to_string()));
            if filled(&meta, "name").is_none() {
                meta.insert("name".into(), json!(folder_name(&folder)));
                meta.insert("_unnamed".into(), json!(true));
            }
            meta.entry("slug")
                .or_insert_with(|| json!(folder_name(&folder)));
            meta.entry("source")
                .or_insert_with(|| json!(folder_name(&source)));
            entries.push(meta);
        }
    }
    entries
}

/// By readable name, `<source>/<name>`, or the source's own slug (`wallhaven-abc123`); one match or none.
pub fn find_entry(root: &Path, name: &str) -> Option<Entry> {
    let entries = list_entries(root);
    for key in ["name", "slug"] {
        let mut matches = entries.iter().filter(|entry| {
            let value = text_of(entry, key).unwrap_or_default();
            let source = text_of(entry, "source").unwrap_or_default();
            name == value || name == format!("{source}/{value}")
        });
        if let (Some(found), None) = (matches.next(), matches.next()) {
            return Some(found.clone());
        }
    }
    None
}

/// Saves the entry as `<source>/<name>/meta.json` without the bookkeeping keys.
pub fn write_entry(root: &Path, entry: &Entry) -> Result<(), AgentError> {
    let mut saved = entry.clone();
    saved.remove("dir");
    saved.remove("_unnamed");
    if entry.get("_unnamed") == Some(&json!(true)) {
        saved.remove("name");
    }
    let source = text_of(entry, "source").unwrap_or_default();
    let name = text_of(entry, "name").unwrap_or_default();
    write_json_atomic(&entry_dir(root, source, name).join("meta.json"), &saved)
}

/// The original and previews of an entry, resolved through the object store.
pub fn entry_files(root: &Path, entry: &Entry) -> ObjectPaths {
    object_paths(
        root,
        text_of(entry, "sha256").unwrap_or_default(),
        text_of(entry, "ext").unwrap_or(DEFAULT_EXT),
    )
}

/// The output of `list --json`: `{"entries": [...]}` with the nine columns, `null` where an entry has none.
pub fn list_json(root: &Path) -> Value {
    let rows: Vec<Value> = list_entries(root)
        .iter()
        .map(|entry| {
            let row: Map<String, Value> = LIST_KEYS
                .iter()
                .map(|key| {
                    (
                        (*key).to_owned(),
                        entry.get(*key).cloned().unwrap_or(Value::Null),
                    )
                })
                .collect();
            Value::Object(row)
        })
        .collect();
    json!({ "entries": rows })
}

fn shown(row: &Value, key: &str) -> String {
    match row.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => "None".to_owned(),
        Some(other) => other.to_string(),
    }
}

/// The output of `list` without `--json`: one line per entry, or a note when the inbox is empty.
pub fn list_text(root: &Path) -> String {
    let listing = list_json(root);
    let rows = listing["entries"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return "the inbox is empty".to_owned();
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|row| {
            format!(
                "{}/{}  {}x{}  {}  {}",
                shown(row, "source"),
                shown(row, "name"),
                shown(row, "width"),
                shown(row, "height"),
                shown(row, "licence"),
                shown(row, "title")
            )
        })
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, source: &str, folder: &str, meta: &str) {
        let dir = inbox_dir(root).join(source).join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("meta.json"), meta).unwrap();
    }

    #[test]
    fn unnamed_entry_takes_its_folder_name() {
        let root = tempfile::tempdir().unwrap();
        put(
            root.path(),
            "wallhaven",
            "wallhaven-abc",
            r#"{"title": "T"}"#,
        );
        put(root.path(), "wallhaven", "broken", "[1]");
        let entries = list_entries(root.path());
        assert_eq!(entries.len(), 1);
        assert_eq!(text_of(&entries[0], "name"), Some("wallhaven-abc"));
        assert_eq!(text_of(&entries[0], "slug"), Some("wallhaven-abc"));
        assert_eq!(text_of(&entries[0], "source"), Some("wallhaven"));
        assert_eq!(entries[0]["_unnamed"], json!(true));
    }

    #[test]
    fn find_by_name_source_name_or_slug() {
        let root = tempfile::tempdir().unwrap();
        put(
            root.path(),
            "pexels",
            "a-001",
            r#"{"name": "a-001", "slug": "pexels-1"}"#,
        );
        put(
            root.path(),
            "pexels",
            "b-001",
            r#"{"name": "b-001", "slug": "pexels-2"}"#,
        );
        for key in ["a-001", "pexels/a-001", "pexels-1", "pexels/pexels-1"] {
            assert_eq!(
                text_of(&find_entry(root.path(), key).unwrap(), "name"),
                Some("a-001")
            );
        }
        assert!(find_entry(root.path(), "nothing").is_none());
    }

    #[test]
    fn write_drops_bookkeeping_keys() {
        let root = tempfile::tempdir().unwrap();
        put(root.path(), "pexels", "a-001", r#"{"name": "a-001"}"#);
        let entry = find_entry(root.path(), "a-001").unwrap();
        write_entry(root.path(), &entry).unwrap();
        let saved = read_json_lenient(&entry_dir(root.path(), "pexels", "a-001").join("meta.json"))
            .unwrap();
        assert_eq!(
            saved,
            json!({"name": "a-001", "slug": "a-001", "source": "pexels"})
        );
    }
}
