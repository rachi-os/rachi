//! `maint add --all-inbox`: every inbox entry that is in no store yet, or a pick spread over the genres (`bulkadd.py`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::Serialize;

use crate::add::{AddOptions, GENRES, MIN_SIZE, add_entry};
use crate::entries::{Entry, filled, list_entries};
use crate::object_store::has_object;
use crate::sources::SourcesFile;
use crate::stores::{Store, load_stores};

#[derive(Debug, Clone, Default)]
pub struct BulkOptions {
    pub licence: Option<String>,
    pub owner_exception: Option<String>,
    pub pick: Option<usize>,
    pub spread_genres: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BulkFailure {
    pub name: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BulkReport {
    pub store: String,
    pub candidates: usize,
    pub picked: Vec<String>,
    pub added: usize,
    pub failed: Vec<BulkFailure>,
    pub dry_run: bool,
}

/// The genre of the sidecar, else the first part of the readable name.
fn entry_genre(entry: &Entry) -> String {
    filled(entry, "genre")
        .or_else(|| filled(entry, "name").and_then(|name| name.split('-').next()))
        .unwrap_or_default()
        .to_owned()
}

fn entry_name(entry: &Entry) -> String {
    filled(entry, "name").unwrap_or_default().to_owned()
}

fn known_hashes(root: &Path) -> Result<BTreeSet<String>, AgentError> {
    let mut known = BTreeSet::new();
    for store in load_stores(root)? {
        let file = SourcesFile::read(&root.join(&store.sources))?;
        known.extend(
            file.images()
                .iter()
                .filter_map(|image| image.sha256.clone()),
        );
    }
    Ok(known)
}

fn big_enough(entry: &Entry) -> bool {
    let number = |key: &str| {
        entry
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
    };
    number("width") >= MIN_SIZE.0 && number("height") >= MIN_SIZE.1
}

/// Inbox entries with their object, new to every store, and (open store) of a known genre and size.
fn eligible(root: &Path, store: &Store) -> Result<Vec<Entry>, AgentError> {
    let known = known_hashes(root)?;
    Ok(list_entries(root)
        .into_iter()
        .filter(|entry| {
            let Some(sha) = filled(entry, "sha256") else {
                return false;
            };
            !known.contains(sha)
                && has_object(root, sha)
                && (!store.open_policy()
                    || (GENRES.contains(&entry_genre(entry).as_str()) && big_enough(entry)))
        })
        .collect())
}

/// Round robin over the genres in listing order: the first of each genre, then the second of each, and so on.
fn spread_by_genre(entries: Vec<Entry>, count: usize) -> Vec<Entry> {
    let mut order: Vec<String> = Vec::new();
    let mut queues: BTreeMap<String, std::collections::VecDeque<Entry>> = BTreeMap::new();
    for entry in entries {
        let genre = entry_genre(&entry);
        if !queues.contains_key(&genre) {
            order.push(genre.clone());
        }
        queues.entry(genre).or_default().push_back(entry);
    }
    let mut picked = Vec::new();
    while picked.len() < count && queues.values().any(|queue| !queue.is_empty()) {
        for genre in &order {
            if picked.len() < count
                && let Some(entry) = queues.get_mut(genre).and_then(|queue| queue.pop_front())
            {
                picked.push(entry);
            }
        }
    }
    picked
}

pub fn add_all(
    root: &Path,
    store: &Store,
    options: &BulkOptions,
) -> Result<BulkReport, AgentError> {
    if options.pick == Some(0) {
        return Err(AgentError::invalid_input("--pick must be at least 1"));
    }
    if options.spread_genres && options.pick.is_none() {
        return Err(AgentError::invalid_input("--spread needs --pick N"));
    }
    if options.pick.is_some() && !options.spread_genres {
        return Err(AgentError::invalid_input("--pick needs --spread genres"));
    }
    let candidates = eligible(root, store)?;
    let total = candidates.len();
    let chosen = match options.pick {
        Some(count) => spread_by_genre(candidates, count),
        None => candidates,
    };
    let mut report = BulkReport {
        store: store.name.clone(),
        candidates: total,
        picked: chosen.iter().map(entry_name).collect(),
        added: 0,
        failed: Vec::new(),
        dry_run: options.dry_run,
    };
    if options.dry_run {
        return Ok(report);
    }
    for entry in &chosen {
        let asked = AddOptions {
            genre: entry_genre(entry),
            licence: options.licence.clone(),
            owner_exception: options.owner_exception.clone(),
            ..AddOptions::default()
        };
        match add_entry(root, store, &entry_name(entry), &asked, false) {
            Ok(_) => report.added += 1,
            Err(error) => report.failed.push(BulkFailure {
                name: entry_name(entry),
                error: error.to_string(),
            }),
        }
    }
    Ok(report)
}

/// The text of the summary: the picked names (dry run), the failures, then the totals.
pub fn format_report(report: &BulkReport) -> String {
    let verb = if report.dry_run { "would add" } else { "added" };
    let mut lines: Vec<String> = Vec::new();
    if report.dry_run {
        lines.extend(report.picked.iter().map(|name| format!("  {name}")));
    }
    lines.extend(
        report
            .failed
            .iter()
            .map(|item| format!("failed {}: {}", item.name, item.error)),
    );
    let count = if report.dry_run {
        report.picked.len()
    } else {
        report.added
    };
    lines.push(format!(
        "{verb} {count} of {} new inbox entries to store {}",
        report.candidates, report.store
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_inbox::{Scratch, Shape};

    fn scratch() -> Scratch {
        let scratch = Scratch::new();
        for (name, genre) in [
            ("landscape-a", "landscape"),
            ("landscape-b", "landscape"),
            ("landscape-c", "landscape"),
            ("night-a", "night"),
            ("night-b", "night"),
            ("space-a", "space"),
            ("unlisted-a", "unlisted"),
        ] {
            scratch.inbox(&Shape::new(name, genre));
        }
        scratch.inbox(&Shape {
            size: (800, 600),
            ..Shape::new("minimal-small", "minimal")
        });
        scratch
    }

    fn picking(count: usize, dry_run: bool) -> BulkOptions {
        BulkOptions {
            owner_exception: Some("2026-12-13".into()),
            pick: Some(count),
            spread_genres: true,
            dry_run,
            ..BulkOptions::default()
        }
    }

    #[test]
    fn bulk_add_pick_spread_genres() {
        let scratch = scratch();
        let store = Store::built_in();
        let first = add_all(scratch.root(), &store, &picking(5, true)).unwrap();
        assert_eq!(
            first.picked,
            [
                "landscape-a",
                "night-a",
                "space-a",
                "landscape-b",
                "night-b"
            ]
        );
        assert_eq!(
            first,
            add_all(scratch.root(), &store, &picking(5, true)).unwrap()
        );
        assert_eq!(first.candidates, 6);
        assert!(!scratch.sources_text().contains("[[image]]"));
        let done = add_all(scratch.root(), &store, &picking(4, false)).unwrap();
        assert_eq!((done.added, done.failed.len()), (4, 0));
        assert_eq!(
            scratch
                .sources_text()
                .matches("exception = \"owner\"")
                .count(),
            4
        );
    }

    #[test]
    fn bulk_add_skips_known_in_any_store() {
        let scratch = scratch();
        let public = Store::built_in();
        add_all(scratch.root(), &public, &picking(3, false)).unwrap();
        let private = Store {
            name: "private".into(),
            repo: "fake/x".into(),
            sources: "local/sources-private.toml".into(),
            visibility: crate::stores::Visibility::Private,
            licences: crate::stores::Policy::Any,
        };
        std::fs::write(
            scratch.root().join("wall.toml"),
            "[[store]]\nname = \"public\"\nrepo = \"fake/x\"\nsources = \"sources.toml\"\n\n\
[[store]]\nname = \"private\"\nrepo = \"fake/x-private\"\nsources = \"local/sources-private.toml\"\nvisibility = \"private\"\nlicences = \"any\"\n",
        )
        .unwrap();
        let options = BulkOptions {
            licence: Some("unknown".into()),
            ..BulkOptions::default()
        };
        let summary = add_all(scratch.root(), &private, &options).unwrap();
        assert_eq!((summary.candidates, summary.added), (5, 5));
        let again = add_all(
            scratch.root(),
            &private,
            &BulkOptions {
                dry_run: true,
                ..options
            },
        )
        .unwrap();
        assert!(again.picked.is_empty());
    }

    #[test]
    fn bulk_add_dry_run_prints_names() {
        let scratch = scratch();
        let report = add_all(scratch.root(), &Store::built_in(), &picking(2, true)).unwrap();
        let text = format_report(&report);
        assert_eq!(
            text,
            "  landscape-a\n  night-a\nwould add 2 of 6 new inbox entries to store public"
        );
    }

    #[test]
    fn bulk_add_option_errors() {
        let scratch = scratch();
        let store = Store::built_in();
        for options in [
            BulkOptions {
                pick: Some(0),
                spread_genres: true,
                ..BulkOptions::default()
            },
            BulkOptions {
                spread_genres: true,
                ..BulkOptions::default()
            },
            BulkOptions {
                pick: Some(3),
                ..BulkOptions::default()
            },
        ] {
            let outcome = add_all(scratch.root(), &store, &options);
            assert_eq!(outcome.unwrap_err().id(), "input.invalid");
        }
    }
}
