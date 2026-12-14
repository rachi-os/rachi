//! What of a repository's sets is already on this machine: read from the user's store, no network.
//!
//! A repository keeps its set files (`<name>.json`, the same shape `set build` writes: `images[].sha256`)
//! in one folder; the downloaded originals sit in one shared folder as `<sha256>.<ext>`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::files::read_json_lenient;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Share {
    pub sets: usize,
    /// Distinct pictures of all sets.
    pub images: usize,
    /// Of those, the ones whose original is in the shared folder.
    pub downloaded: usize,
}

impl Share {
    /// `downloaded / images`, 0 when there are no pictures.
    pub fn fraction(&self) -> f64 {
        if self.images == 0 {
            0.0
        } else {
            #[expect(
                clippy::cast_precision_loss,
                reason = "counts of pictures, far below 2^52"
            )]
            let share = self.downloaded as f64 / self.images as f64;
            share
        }
    }
}

fn set_files(sets_dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = fs::read_dir(sets_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect()
}

fn hashes_of(set_file: &Path) -> Vec<String> {
    let Some(document) = read_json_lenient(set_file) else {
        return Vec::new();
    };
    document["images"]
        .as_array()
        .map(|images| {
            images
                .iter()
                .filter_map(|image| image["sha256"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn downloaded_hashes(objects_dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = fs::read_dir(objects_dir) else {
        return BTreeSet::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            entry
                .path()
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .collect()
}

/// The sets in `sets_dir` and how much of them is in `objects_dir`; a missing folder is zero.
pub fn local_share(sets_dir: &Path, objects_dir: &Path) -> Share {
    let files = set_files(sets_dir);
    let listed: BTreeSet<String> = files.iter().flat_map(|file| hashes_of(file)).collect();
    let present = downloaded_hashes(objects_dir);
    Share {
        sets: files.len(),
        images: listed.len(),
        downloaded: listed.intersection(&present).count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_local_is_zero() {
        let folder = tempfile::tempdir().expect("a folder");
        let share = local_share(&folder.path().join("sets"), &folder.path().join("objects"));
        assert_eq!(share, Share::default());
        assert!(share.fraction().abs() < f64::EPSILON);
    }

    #[test]
    fn counts_sets_and_downloaded_pictures_once_each() {
        let folder = tempfile::tempdir().expect("a folder");
        let sets = folder.path().join("sets");
        let objects = folder.path().join("objects");
        fs::create_dir_all(&sets).expect("sets");
        fs::create_dir_all(&objects).expect("objects");
        fs::write(
            sets.join("set-2026.11.json"),
            r#"{"images":[{"sha256":"aa"},{"sha256":"bb"}]}"#,
        )
        .expect("set");
        fs::write(
            sets.join("set-2026.12.json"),
            r#"{"images":[{"sha256":"bb"},{"sha256":"cc"}]}"#,
        )
        .expect("set");
        fs::write(sets.join("notes.txt"), "not a set").expect("other");
        fs::write(objects.join("bb.jpg"), "x").expect("object");
        let share = local_share(&sets, &objects);
        assert_eq!(
            share,
            Share {
                sets: 2,
                images: 3,
                downloaded: 1
            }
        );
        assert!((share.fraction() - 1.0 / 3.0).abs() < 1e-9);
    }
}
