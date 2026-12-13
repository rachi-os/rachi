//! `local/rejected.json`: the owner's "no" list, so that a pull never brings a rejected image back.
//!
//! One record per rejected image. Moving the inbox entry to `local/rejected/` belongs to the reject command.

use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use serde::{Deserialize, Serialize};

use crate::error::io_failure;
use crate::files::{read_json_lenient, write_json_atomic};
use crate::object_store::local_dir;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub source: Option<String>,
    pub slug: Option<String>,
    pub page_url: Option<String>,
    pub image_url: Option<String>,
    pub sha256: Option<String>,
    pub ahash: Option<String>,
    pub name: Option<String>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub rejected_at: String,
}

pub fn records_path(root: &Path) -> PathBuf {
    local_dir(root).join("rejected.json")
}

/// The records on disk; a missing file, a file that is not a list and entries that are not records are skipped.
pub fn load_records(root: &Path) -> Vec<Record> {
    let Some(serde_json::Value::Array(items)) = read_json_lenient(&records_path(root)) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect()
}

/// Adds the record, replacing an older one of the same source and slug, and writes the file atomically.
pub fn add_record(root: &Path, record: Record) -> Result<(), AgentError> {
    let mut records = load_records(root);
    records.retain(|old| (&old.source, &old.slug) != (&record.source, &record.slug));
    records.push(record);
    write_json_atomic(&records_path(root), &records)
}

/// The rejected images of a root, for the cheap checks of a download run.
#[derive(Debug, Clone, Default)]
pub struct Rejected {
    records: Vec<Record>,
    hashes: Vec<u64>,
}

impl Rejected {
    pub fn load(root: &Path) -> Self {
        Self::from_records(load_records(root))
    }

    pub fn from_records(records: Vec<Record>) -> Self {
        let hashes = records
            .iter()
            .filter_map(|record| u64::from_str_radix(record.ahash.as_deref()?, 16).ok())
            .collect();
        Self { records, hashes }
    }

    pub fn has_slug(&self, source: &str, slug: &str) -> bool {
        self.records.iter().any(|record| {
            record.source.as_deref() == Some(source) && record.slug.as_deref() == Some(slug)
        })
    }

    pub fn has_sha(&self, sha: &str) -> bool {
        self.records
            .iter()
            .any(|record| record.sha256.as_deref() == Some(sha) && !sha.is_empty())
    }

    /// Some rejected picture differs from `ahash` in at most `distance` bits.
    pub fn near(&self, ahash: u64, distance: u32) -> bool {
        self.hashes
            .iter()
            .any(|other| (ahash ^ other).count_ones() <= distance)
    }
}

/// One name per line, the first tab-separated column; blank and `#` lines are ignored.
pub fn read_names(path: &Path) -> Result<Vec<String>, AgentError> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| AgentError::invalid_input(io_failure(path, error).message().to_owned()))?;
    Ok(text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .filter_map(|line| {
            let name = line.split('\t').next().unwrap_or("").trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn record(slug: &str, sha: &str, ahash: &str, reason: &str) -> Record {
        Record {
            source: Some("wallhaven".into()),
            slug: Some(slug.into()),
            page_url: Some(format!("https://example.org/{slug}")),
            image_url: Some(format!("https://img.example/{slug}.jpg")),
            sha256: Some(sha.into()),
            ahash: Some(ahash.into()),
            name: Some(slug.into()),
            reason: reason.into(),
            rejected_at: "2026-12-14T10:00:00Z".into(),
        }
    }

    #[test]
    fn from_file_reads_first_column_and_skips_comments() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("names.txt");
        fs::write(&path, "# header\n\nfirst\tnote\n  second  \n\t\n").unwrap();
        assert_eq!(read_names(&path).unwrap(), ["first", "second"]);
    }

    #[test]
    fn unreadable_names_file_is_invalid_input() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            read_names(&dir.path().join("none")).unwrap_err().id(),
            "input.invalid"
        );
    }

    #[test]
    fn add_writes_every_field_and_replaces_the_same_slug() {
        let root = tempfile::tempdir().unwrap();
        add_record(root.path(), record("a", "s1", "ff", "video game still")).unwrap();
        add_record(root.path(), record("b", "s2", "00", "x")).unwrap();
        add_record(root.path(), record("a", "s1", "ff", "second thoughts")).unwrap();
        let records = load_records(root.path());
        assert_eq!(records.len(), 2);
        assert_eq!(records[1].slug.as_deref(), Some("a"));
        assert_eq!(records[1].reason, "second thoughts");
        let text = fs::read_to_string(records_path(root.path())).unwrap();
        for key in [
            "source",
            "slug",
            "page_url",
            "image_url",
            "sha256",
            "ahash",
            "name",
            "reason",
            "rejected_at",
        ] {
            assert!(text.contains(&format!("\"{key}\"")), "{key}");
        }
        assert!(text.ends_with("]\n"));
    }

    #[test]
    fn lookups_by_slug_sha_and_near_hash() {
        let root = tempfile::tempdir().unwrap();
        add_record(root.path(), record("a", "s1", "00000000000000ff", "no")).unwrap();
        let rejected = Rejected::load(root.path());
        assert!(rejected.has_slug("wallhaven", "a"));
        assert!(!rejected.has_slug("pexels", "a"));
        assert!(rejected.has_sha("s1"));
        assert!(!rejected.has_sha(""));
        assert!(rejected.near(0xff, 0));
        assert!(rejected.near(0x0f, 4));
        assert!(!rejected.near(0x0f, 3));
    }

    #[test]
    fn missing_or_malformed_file_means_nothing_rejected() {
        let root = tempfile::tempdir().unwrap();
        assert!(load_records(root.path()).is_empty());
        fs::create_dir_all(local_dir(root.path())).unwrap();
        fs::write(records_path(root.path()), "{\"not\": \"a list\"}").unwrap();
        assert!(load_records(root.path()).is_empty());
        fs::write(records_path(root.path()), "[1, {\"slug\": \"k\"}, \"x\"]").unwrap();
        assert_eq!(load_records(root.path()).len(), 1);
        assert!(!Rejected::load(root.path()).has_sha("k"));
    }
}
