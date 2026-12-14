//! Applications: the desktop entries of the XDG data directories.
//!
//! The action id of a row is the desktop id (`org.example.App.desktop`; a subdirectory becomes `-`),
//! the same for every run. A directory earlier in the list hides a later entry of the same id. The
//! `Exec` line is never read: starting an app is `rachi summon`'s business.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use rachi_launcher_core::{Item, ItemKind, Mode, Provider, ProviderError, Query};

/// Entries taken in one scan; the rest is not looked at.
pub const MAX_ENTRIES: usize = 5000;
/// Subdirectories of `applications` that are looked into.
pub const MAX_DEPTH: usize = 3;
/// A desktop file bigger than this is skipped.
const MAX_FILE_BYTES: u64 = 64 * 1024;

pub struct AppsProvider {
    directories: Vec<PathBuf>,
}

impl AppsProvider {
    /// `directories` are the `applications` directories, most important first.
    pub fn new(directories: Vec<PathBuf>) -> Self {
        Self { directories }
    }

    fn scan(&self) -> Vec<Item> {
        let mut seen = BTreeSet::new();
        let mut items = Vec::new();
        for directory in &self.directories {
            collect(directory, "", 0, &mut seen, &mut items);
        }
        items
    }
}

fn collect(
    directory: &Path,
    prefix: &str,
    depth: usize,
    seen: &mut BTreeSet<String>,
    items: &mut Vec<Item>,
) {
    let Ok(listing) = fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<_> = listing.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if seen.len() >= MAX_ENTRIES {
            return;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth < MAX_DEPTH {
            collect(
                &entry.path(),
                &format!("{prefix}{name}-"),
                depth + 1,
                seen,
                items,
            );
        } else if kind.is_file() && name.ends_with(".desktop") {
            let id = format!("{prefix}{name}");
            if seen.contains(&id) {
                continue;
            }
            seen.insert(id.clone());
            if let Some(item) = read_entry(&entry.path(), id) {
                items.push(item);
            }
        }
    }
}

fn read_entry(path: &Path, id: String) -> Option<Item> {
    if fs::metadata(path).ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let (mut name, mut comment, mut icon) = (None, None, String::new());
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Type" if value.trim() != "Application" => return None,
            "NoDisplay" | "Hidden" if value.trim() == "true" => return None,
            "Name" => name = Some(value.trim().to_owned()),
            "Comment" => comment = Some(value.trim().to_owned()),
            "Icon" => value.trim().clone_into(&mut icon),
            _ => {}
        }
    }
    Some(Item {
        kind: ItemKind::App,
        title: name.filter(|name| !name.is_empty())?,
        subtitle: comment.unwrap_or_default(),
        icon_name: icon,
        action_id: id,
    })
}

impl Provider for AppsProvider {
    fn name(&self) -> &str {
        "apps"
    }

    fn modes(&self) -> &[Mode] {
        &[Mode::Default]
    }

    fn query(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(self.scan())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(directory: &Path, name: &str, text: &str) {
        let path = directory.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn apps_read_desktop_entries_and_skip_hidden_ones() {
        let user = tempfile::tempdir().unwrap();
        let system = tempfile::tempdir().unwrap();
        write(
            user.path(),
            "fox.desktop",
            "[Desktop Entry]\nType=Application\nName=Fox\nComment=Browse\nIcon=fox\nExec=fox %u\n",
        );
        write(
            system.path(),
            "fox.desktop",
            "[Desktop Entry]\nName=Other Fox\n",
        );
        write(
            system.path(),
            "tool.desktop",
            "[Desktop Entry]\nName=Tool\nNoDisplay=true\n",
        );
        write(
            system.path(),
            "gone.desktop",
            "[Desktop Entry]\nName=Gone\nHidden=true\n",
        );
        write(
            system.path(),
            "link.desktop",
            "[Desktop Entry]\nType=Link\nName=Link\n",
        );
        write(
            system.path(),
            "nameless.desktop",
            "[Desktop Entry]\nType=Application\n",
        );
        write(
            system.path(),
            "vendor/edit.desktop",
            "[Desktop Entry]\nName=Edit\n[Desktop Action new]\nName=New window\n",
        );
        write(
            system.path(),
            "notes.txt",
            "[Desktop Entry]\nName=Not an entry\n",
        );
        let provider = AppsProvider::new(vec![user.path().to_owned(), system.path().to_owned()]);
        let mut rows = provider.query(&Query::parse("")).unwrap();
        rows.sort_by(|left, right| left.action_id.cmp(&right.action_id));
        let seen: Vec<(&str, &str, &str, &str)> = rows
            .iter()
            .map(|row| {
                (
                    row.action_id.as_str(),
                    row.title.as_str(),
                    row.subtitle.as_str(),
                    row.icon_name.as_str(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("fox.desktop", "Fox", "Browse", "fox"),
                ("vendor-edit.desktop", "Edit", "", ""),
            ]
        );
        assert!(rows.iter().all(|row| row.kind == ItemKind::App));
    }

    #[test]
    fn a_missing_directory_is_no_error() {
        let provider = AppsProvider::new(vec![PathBuf::from("/nonexistent-for-test/applications")]);
        assert!(provider.query(&Query::parse("x")).unwrap().is_empty());
    }
}
