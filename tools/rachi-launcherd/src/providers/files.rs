//! Files (`/`): a bounded breadth-first walk of the home directory.
//!
//! Bounds: [`MAX_DEPTH`] levels, [`MAX_VISITED`] directory entries looked at, [`MAX_MATCHES`] rows.
//! Names that begin with a dot are not entered or listed, symbolic links are listed but never
//! followed, names that are not UTF-8 are skipped. The text matches a part of the name, ignoring case.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use rachi_launcher_core::{Item, ItemKind, Mode, Provider, ProviderError, Query};

pub const MAX_DEPTH: usize = 5;
pub const MAX_VISITED: usize = 20_000;
pub const MAX_MATCHES: usize = 100;

pub struct FilesProvider {
    root: Option<PathBuf>,
}

impl FilesProvider {
    /// `root` is the home directory; without one the provider is unavailable.
    pub fn new(root: Option<PathBuf>) -> Self {
        Self { root }
    }
}

fn walk(root: &Path, needle: &str) -> Vec<Item> {
    let needle = needle.to_lowercase();
    let mut matches = Vec::new();
    let mut visited = 0;
    let mut pending = VecDeque::from([(root.to_owned(), 0_usize)]);
    while let Some((directory, depth)) = pending.pop_front() {
        let Ok(listing) = fs::read_dir(&directory) else {
            continue;
        };
        let mut entries: Vec<_> = listing.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            visited += 1;
            if visited > MAX_VISITED {
                return matches;
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            if name.to_lowercase().contains(&needle) {
                matches.push(row(&directory, &name, &entry.path()));
                if matches.len() >= MAX_MATCHES {
                    return matches;
                }
            }
            let is_directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_directory && depth + 1 < MAX_DEPTH {
                pending.push_back((entry.path(), depth + 1));
            }
        }
    }
    matches
}

fn row(directory: &Path, name: &str, path: &Path) -> Item {
    Item {
        kind: ItemKind::File,
        title: name.to_owned(),
        subtitle: directory.to_string_lossy().into_owned(),
        icon_name: String::new(),
        action_id: format!("file:{}", path.to_string_lossy()),
    }
}

impl Provider for FilesProvider {
    fn name(&self) -> &str {
        "files"
    }

    fn modes(&self) -> &[Mode] {
        &[Mode::Files]
    }

    fn query(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        let root = self.root.as_deref().ok_or_else(|| {
            ProviderError::Unavailable("the home directory is not known".to_owned())
        })?;
        if query.text.is_empty() {
            return Ok(Vec::new());
        }
        Ok(walk(root, &query.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &Path, relative: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    fn titles(provider: &FilesProvider, raw: &str) -> Vec<String> {
        let mut titles: Vec<String> = provider
            .query(&Query::parse(raw))
            .unwrap()
            .into_iter()
            .map(|item| item.title)
            .collect();
        titles.sort();
        titles
    }

    #[test]
    fn files_match_names_and_skip_hidden_and_deep_ones() {
        let home = tempfile::tempdir().unwrap();
        touch(home.path(), "Report.txt");
        touch(home.path(), "docs/report-2.md");
        touch(home.path(), ".secret/report-3.md");
        touch(home.path(), ".report-4");
        touch(home.path(), "a/b/c/d/e/report-deep.md");
        touch(home.path(), "a/b/c/d/report-edge.md");
        let provider = FilesProvider::new(Some(home.path().to_owned()));
        assert_eq!(
            titles(&provider, "/REPORT"),
            ["Report.txt", "report-2.md", "report-edge.md"]
        );
        assert!(titles(&provider, "/").is_empty());
    }

    #[test]
    fn files_stop_at_the_match_limit_and_do_not_follow_links() {
        let home = tempfile::tempdir().unwrap();
        for index in 0..MAX_MATCHES + 20 {
            touch(home.path(), &format!("song-{index:03}.mp3"));
        }
        std::os::unix::fs::symlink(home.path(), home.path().join("loop-song")).unwrap();
        let provider = FilesProvider::new(Some(home.path().to_owned()));
        let rows = provider.query(&Query::parse("/song")).unwrap();
        assert_eq!(rows.len(), MAX_MATCHES);
        assert!(rows.iter().all(|row| row.action_id.starts_with("file:")));
    }

    #[test]
    fn without_a_home_the_provider_is_unavailable() {
        let provider = FilesProvider::new(None);
        assert!(matches!(
            provider.query(&Query::parse("/x")),
            Err(ProviderError::Unavailable(_))
        ));
    }
}
