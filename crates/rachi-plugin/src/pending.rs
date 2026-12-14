//! What an interrupted install, update, rollback or uninstall leaves behind, found by name.
//!
//! Hidden entries (`.<id>.*`) in the plugins directory and the receipts directory are scratch of
//! a change: staging, the sides moved aside, journals, temp files. Two kinds are kept on purpose
//! and are not leftovers: `.<id>.previous` and `.<id>.previous.json`, the version a rollback goes
//! back to. A journal is reported apart from the other leftovers, because `recover` settles it.

use std::fs;
use std::path::{Path, PathBuf};

/// The findings ids of this module.
pub const JOURNAL_PENDING: &str = "plugin.journal_pending";
pub const LEFTOVER: &str = "plugin.leftover";

const JOURNAL_SUFFIXES: [&str; 2] = [".install-journal.json", ".change-journal.json"];
const KEPT_SUFFIXES: [&str; 2] = [".previous", ".previous.json"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    /// Journals of an interrupted change: `(plugin id, path)`.
    pub journals: Vec<(String, PathBuf)>,
    /// Hidden scratch entries no journal explains by itself.
    pub leftovers: Vec<PathBuf>,
}

/// Scans both directories; a missing one has nothing in it.
pub fn scan(plugins_dir: &Path, receipts_dir: &Path) -> Pending {
    let mut pending = Pending::default();
    for directory in [plugins_dir, receipts_dir] {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let Some(hidden) = name.strip_prefix('.') else {
                continue;
            };
            if let Some(id) = journal_id(hidden) {
                pending.journals.push((id.to_owned(), path));
            } else if !KEPT_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)) {
                pending.leftovers.push(path);
            }
        }
    }
    pending
}

/// The plugin id of a journal named `<id>.install-journal.json` or `<id>.change-journal.json`.
fn journal_id(hidden: &str) -> Option<&str> {
    JOURNAL_SUFFIXES
        .iter()
        .find_map(|suffix| hidden.strip_suffix(suffix))
}
