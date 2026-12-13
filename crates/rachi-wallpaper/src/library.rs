//! `local/library/<genre>/<name>.<ext>`: hard links to the objects, for browsing in a file manager (`library.py`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::Serialize;

use crate::entries::{entry_files, filled, list_entries, text_of};
use crate::error::io_failure;
use crate::object_store::local_dir;

const PLAIN_EXTENSIONS: [&str; 2] = ["jpg", "png"];
const UNSORTED: &str = "unsorted";

pub fn library_dir(root: &Path) -> PathBuf {
    local_dir(root).join("library")
}

/// What `rebuild` did; the JSON is the `library --json` output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LibraryReport {
    pub path: String,
    pub files: usize,
    pub linked: usize,
    pub removed: usize,
    pub warnings: Vec<String>,
}

/// `{library path: object path}` for every entry that has its files.
pub fn wanted(root: &Path) -> BTreeMap<PathBuf, PathBuf> {
    let mut result = BTreeMap::new();
    for entry in list_entries(root) {
        if filled(&entry, "sha256").is_none() {
            continue;
        }
        let files = entry_files(root, &entry);
        if !files.original.is_file() {
            continue;
        }
        let folder = library_dir(root).join(filled(&entry, "genre").unwrap_or(UNSORTED));
        let name = text_of(&entry, "name").unwrap_or_default();
        let ext = files
            .original
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if !PLAIN_EXTENSIONS.contains(&ext.as_str()) && files.screen.is_file() {
            result.insert(folder.join(format!("{name}.screen.webp")), files.screen);
        }
        result.insert(folder.join(format!("{name}.{ext}")), files.original);
    }
    result
}

/// Every path below `base`, folders and files, in sorted order.
fn walk(base: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![base.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let Ok(reader) = fs::read_dir(&folder) else {
            continue;
        };
        for child in reader.filter_map(|child| child.ok()) {
            let path = child.path();
            if path.is_dir() {
                pending.push(path.clone());
            }
            found.push(path);
        }
    }
    found.sort();
    found
}

fn same_file(path: &Path, source: &Path) -> bool {
    match (fs::metadata(path), fs::metadata(source)) {
        (Ok(left), Ok(right)) => left.dev() == right.dev() && left.ino() == right.ino(),
        _ => false,
    }
}

fn link_or_copy(
    link: &impl Fn(&Path, &Path) -> io::Result<()>,
    source: &Path,
    target: &Path,
    warnings: &mut Vec<String>,
) -> Result<(), AgentError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| io_failure(parent, error))?;
    }
    if link(source, target).is_err() {
        fs::copy(source, target).map_err(|error| io_failure(target, error))?;
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        let warning =
            format!("hard link not possible for {name}; copied instead (library uses extra space)");
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
    Ok(())
}

/// Makes the library match the entries: links what is missing, removes what no longer matches.
pub fn rebuild(root: &Path) -> Result<LibraryReport, AgentError> {
    rebuild_with(root, |source, target| fs::hard_link(source, target))
}

/// `rebuild` with the linking step given, so a failing link can be tried (`rebuild` links with `fs::hard_link`).
pub fn rebuild_with(
    root: &Path,
    link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<LibraryReport, AgentError> {
    let base = library_dir(root);
    let wanted_paths = wanted(root);
    let (mut warnings, mut linked, mut removed) = (Vec::new(), 0, 0);
    for path in walk(&base).into_iter().filter(|path| path.is_file()) {
        let keep = wanted_paths
            .get(&path)
            .is_some_and(|source| same_file(&path, source));
        if !keep {
            fs::remove_file(&path).map_err(|error| io_failure(&path, error))?;
            removed += 1;
        }
    }
    for (target, source) in &wanted_paths {
        if !target.exists() {
            link_or_copy(&link, source, target, &mut warnings)?;
            linked += 1;
        }
    }
    for folder in walk(&base).into_iter().rev().filter(|path| path.is_dir()) {
        let _ = fs::remove_dir(&folder);
    }
    Ok(LibraryReport {
        path: base.display().to_string(),
        files: wanted_paths.len(),
        linked,
        removed,
        warnings,
    })
}

/// The files of the library relative to it, sorted.
pub fn listing(root: &Path) -> Vec<String> {
    let base = library_dir(root);
    let mut names: Vec<String> = walk(&base)
        .into_iter()
        .filter(|path| path.is_file())
        .filter_map(|path| {
            path.strip_prefix(&base)
                .ok()
                .map(|rel| rel.display().to_string())
        })
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_store::{inbox_dir, object_paths};

    const SHA: &str = "ab11111111111111111111111111111111111111111111111111111111111111";

    fn populate(root: &Path, ext: &str) {
        let paths = object_paths(root, SHA, ext);
        fs::create_dir_all(paths.original.parent().unwrap()).unwrap();
        fs::write(&paths.original, b"image").unwrap();
        fs::write(&paths.screen, b"screen").unwrap();
        let folder = inbox_dir(root).join("wallhaven").join("landscape-fog-001");
        fs::create_dir_all(&folder).unwrap();
        let meta = format!(
            r#"{{"name": "landscape-fog-001", "genre": "landscape", "sha256": "{SHA}", "ext": "{ext}"}}"#
        );
        fs::write(folder.join("meta.json"), meta).unwrap();
    }

    #[test]
    fn library_file_is_a_hard_link_to_the_object() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path(), "png");
        let report = rebuild(root.path()).unwrap();
        let link = library_dir(root.path()).join("landscape/landscape-fog-001.png");
        let original = object_paths(root.path(), SHA, "png").original;
        assert_eq!(
            fs::metadata(&link).unwrap().ino(),
            fs::metadata(&original).unwrap().ino()
        );
        assert!(fs::metadata(&original).unwrap().nlink() >= 2);
        assert_eq!((report.files, report.linked, report.removed), (1, 1, 0));
        assert!(report.warnings.is_empty());
        assert_eq!(rebuild(root.path()).unwrap().linked, 0);
    }

    #[test]
    fn screen_preview_is_linked_for_other_formats() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path(), "webp");
        rebuild(root.path()).unwrap();
        assert_eq!(
            listing(root.path()),
            [
                "landscape/landscape-fog-001.screen.webp",
                "landscape/landscape-fog-001.webp"
            ]
        );
    }

    #[test]
    fn library_links_and_removes() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path(), "png");
        rebuild(root.path()).unwrap();
        let stale = library_dir(root.path()).join("old/gone-thing-001.jpg");
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, b"x").unwrap();
        let report = rebuild(root.path()).unwrap();
        assert!(!stale.exists());
        assert!(!stale.parent().unwrap().exists());
        assert_eq!(report.removed, 1);
        fs::remove_dir_all(inbox_dir(root.path())).unwrap();
        rebuild(root.path()).unwrap();
        assert!(listing(root.path()).is_empty());
        assert!(object_paths(root.path(), SHA, "png").original.is_file());
    }

    #[test]
    fn a_copy_that_is_not_the_object_is_replaced() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path(), "png");
        let link = library_dir(root.path()).join("landscape/landscape-fog-001.png");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        fs::write(&link, b"image").unwrap();
        let report = rebuild(root.path()).unwrap();
        assert_eq!((report.removed, report.linked), (1, 1));
    }

    #[test]
    fn copy_fallback_warns() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path(), "png");
        let report =
            rebuild_with(root.path(), |_, _| Err(io::Error::other("cross-device"))).unwrap();
        assert_eq!(report.warnings.len(), 1);
        assert_eq!(listing(root.path()).len(), 1);
    }
}
