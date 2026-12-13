//! `local/rejected.json`: the owner's "no" list, so that a pull never brings a rejected image back.
//!
//! One record per rejected image. `reject` moves the inbox entry to `local/rejected/<source>/<name>/` and records it.

use std::fs;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::entries::{find_entry, list_entries, text_of, write_entry};
use crate::error::io_failure;
use crate::files::{read_json_lenient, write_json_atomic};
use crate::library::rebuild;
use crate::object_store::{Index, local_dir};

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

/// What `reject` did: the entries moved (`<source>/<name>`) and the names it skipped, with the reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RejectReport {
    pub rejected: Vec<String>,
    pub unknown: Vec<String>,
    pub dry_run: bool,
}

pub fn rejected_dir(root: &Path) -> PathBuf {
    local_dir(root).join("rejected")
}

fn record_of(entry: &crate::entries::Entry, reason: &str, now: &str) -> Record {
    let field = |key: &str| text_of(entry, key).map(str::to_owned);
    Record {
        source: field("source"),
        slug: field("slug"),
        page_url: field("page_url"),
        image_url: field("image_url"),
        sha256: field("sha256"),
        ahash: field("ahash"),
        name: field("name"),
        reason: reason.to_owned(),
        rejected_at: now.to_owned(),
    }
}

/// Takes `full` out of the `also_from` lists of the other entries.
fn forget_duplicate(root: &Path, full: &str) -> Result<(), AgentError> {
    for mut other in list_entries(root) {
        let Some(Value::Array(also)) = other.get("also_from") else {
            continue;
        };
        if !also.iter().any(|item| item.as_str() == Some(full)) {
            continue;
        }
        let kept: Vec<Value> = also
            .iter()
            .filter(|item| item.as_str() != Some(full))
            .cloned()
            .collect();
        if kept.is_empty() {
            other.remove("also_from");
        } else {
            other.insert("also_from".into(), json!(kept));
        }
        write_entry(root, &other)?;
    }
    Ok(())
}

/// Moves inbox entries to `local/rejected/`, records them and rebuilds the library. Unknown names (and names
/// whose target already exists) are reported and skipped. The objects stay until `gc`. `now` is the time of the
/// records; with `dry_run` nothing is written.
pub fn reject(
    root: &Path,
    names: &[String],
    reason: &str,
    now: &str,
    dry_run: bool,
) -> Result<RejectReport, AgentError> {
    let (mut done, mut unknown) = (Vec::<String>::new(), Vec::<String>::new());
    let mut index = Index::load(root);
    let mut records = load_records(root);
    for name in names {
        let Some(entry) = find_entry(root, name) else {
            if !unknown.contains(name) {
                unknown.push(name.clone());
            }
            continue;
        };
        let source = text_of(&entry, "source").unwrap_or_default();
        let entry_name = text_of(&entry, "name").unwrap_or_default();
        let full = format!("{source}/{entry_name}");
        if done.contains(&full) {
            continue;
        }
        let target = rejected_dir(root).join(source).join(entry_name);
        if target.exists() {
            unknown.push(format!("{name} (local/rejected/{full} already exists)"));
            continue;
        }
        done.push(full.clone());
        if dry_run {
            continue;
        }
        let record = record_of(&entry, reason, now);
        records.retain(|old| (&old.source, &old.slug) != (&record.source, &record.slug));
        records.push(record);
        let from = PathBuf::from(text_of(&entry, "dir").unwrap_or_default());
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| io_failure(parent, error))?;
        }
        fs::rename(&from, &target).map_err(|error| io_failure(&from, error))?;
        index
            .ids
            .retain(|_, value| value.get("entry").and_then(Value::as_str) != Some(full.as_str()));
        forget_duplicate(root, &full)?;
    }
    if !done.is_empty() && !dry_run {
        write_json_atomic(&records_path(root), &records)?;
        index.save()?;
        rebuild(root)?;
    }
    Ok(RejectReport {
        rejected: done,
        unknown,
        dry_run,
    })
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

    const SHA: &str = "ab11111111111111111111111111111111111111111111111111111111111111";
    const NOW: &str = "2026-12-14T10:00:00Z";

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    fn inbox_entry(root: &Path) {
        let dir = crate::object_store::inbox_dir(root).join("wallhaven/city-001");
        fs::create_dir_all(&dir).unwrap();
        let meta = json!({"name": "city-001", "slug": "wallhaven-abc", "source": "wallhaven", "genre": "city",
            "sha256": SHA, "ext": "png", "page_url": "https://w.example/abc", "ahash": "00ff"});
        fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
        let objects = crate::object_store::object_paths(root, SHA, "png");
        fs::create_dir_all(objects.original.parent().unwrap()).unwrap();
        fs::write(&objects.original, b"x").unwrap();
        write_json_atomic(
            &crate::object_store::index_path(root),
            &json!({"ids": {"wallhaven:abc": {"sha256": SHA, "entry": "wallhaven/city-001"}}}),
        )
        .unwrap();
    }

    #[test]
    fn reject_moves_and_records() {
        let root = tempfile::tempdir().unwrap();
        inbox_entry(root.path());
        rebuild(root.path()).unwrap();
        assert!(!crate::library::listing(root.path()).is_empty());
        let report = reject(
            root.path(),
            &names(&["city-001", "nope"]),
            "video game still",
            NOW,
            false,
        )
        .unwrap();
        assert_eq!(report.rejected, ["wallhaven/city-001"]);
        assert_eq!(report.unknown, ["nope"]);
        assert!(list_entries(root.path()).is_empty());
        assert!(
            rejected_dir(root.path())
                .join("wallhaven/city-001/meta.json")
                .is_file()
        );
        assert!(crate::library::listing(root.path()).is_empty());
        assert!(Index::load(root.path()).ids.is_empty());
        assert!(
            crate::object_store::object_paths(root.path(), SHA, "png")
                .original
                .is_file()
        );
        let record = &load_records(root.path())[0];
        assert_eq!(record.slug.as_deref(), Some("wallhaven-abc"));
        assert_eq!(record.reason, "video game still");
        assert_eq!(record.sha256.as_deref(), Some(SHA));
        assert_eq!(record.ahash.as_deref(), Some("00ff"));
        assert_eq!(record.rejected_at, NOW);
    }

    #[test]
    fn reject_unknown_skipped() {
        let root = tempfile::tempdir().unwrap();
        inbox_entry(root.path());
        let report = reject(
            root.path(),
            &names(&["ghost", "ghost", "city-001"]),
            "",
            NOW,
            false,
        )
        .unwrap();
        assert_eq!(report.unknown, ["ghost"]);
        assert_eq!(report.rejected, ["wallhaven/city-001"]);
        assert_eq!(load_records(root.path()).len(), 1);
    }

    #[test]
    fn reject_dry_run_writes_nothing() {
        let root = tempfile::tempdir().unwrap();
        inbox_entry(root.path());
        let report = reject(root.path(), &names(&["city-001"]), "x", NOW, true).unwrap();
        assert_eq!(report.rejected, ["wallhaven/city-001"]);
        assert!(report.dry_run);
        assert_eq!(list_entries(root.path()).len(), 1);
        assert!(!records_path(root.path()).exists());
        assert!(!rejected_dir(root.path()).exists());
        assert_eq!(Index::load(root.path()).ids.len(), 1);
    }
}
