//! `Fetcher`: addresses and items in, objects of the store and inbox entries out (`fetch.py`, the download
//! half; the query runner is `maint pull`). Everything that touches the network goes through [`Web`], every
//! image tool through [`Imaging`], so tests run with neither.

mod blocked;
mod crawl;
mod download;
mod entry;
mod pull;
mod rebased;
mod resolve;
mod result;
mod search;
mod size;
mod web;

use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use rachi_wallpaper::entries::entry_dir;
use rachi_wallpaper::{ContentFilter, Filter, Imaging, Index, Rejected, has_object};
use serde_json::{Value, json};

use crate::sources::{Item, classify_url, item_key, normalise_url, url_key};

pub use crawl::{MAX_LISTING_PAGES, ZastavokWalk};
pub use pull::{GenreSummary, PullOptions, PullSummary};
pub use rebased::Rebased;
pub use resolve::resolve;
pub use result::{FetchResult, Status};
pub use search::{Candidate, MAX_SEARCH_PAGES, search_candidates};
pub use size::check_size;
pub use web::Web;

/// Two pictures whose average hashes differ in at most this many bits are the same picture.
pub const NEAR_DUPLICATE_DISTANCE: u32 = 5;

#[derive(Debug, Clone, Default)]
pub struct FetchOptions {
    /// Fetch again what the index already knows, and keep near-duplicates.
    pub force: bool,
    /// `--atleast`: smaller images are refused.
    pub min_size: Option<(u32, u32)>,
    /// The genre that names the entry and is written into it.
    pub genre: Option<String>,
}

/// What the index knows of a source id, with no network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    Entry { entry: String, sha: String },
    Object { sha: String },
    Skipped(String),
}

pub struct Fetcher<Network: Web, Tool: Imaging> {
    root: PathBuf,
    web: Network,
    imaging: Tool,
    index: Index,
    rejected: Rejected,
    filter: ContentFilter,
    pexels_key: Option<String>,
    hashes: Option<Vec<(u64, String)>>,
    notes: Vec<String>,
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    pub fn new(
        root: &Path,
        web: Network,
        imaging: Tool,
        filter: Filter,
        pexels_key: Option<String>,
    ) -> Self {
        Self {
            root: root.to_path_buf(),
            web,
            imaging,
            index: Index::load(root),
            rejected: Rejected::load(root),
            filter: ContentFilter::new(filter),
            pexels_key,
            hashes: None,
            notes: Vec::new(),
        }
    }

    pub fn web(&self) -> &Network {
        &self.web
    }

    pub fn web_mut(&mut self) -> &mut Network {
        &mut self.web
    }

    /// Why things were skipped, one line each, in the order it happened.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    fn entry_exists(&self, name: &str) -> bool {
        name.split_once('/').is_some_and(|(source, rest)| {
            entry_dir(&self.root, source, rest)
                .join("meta.json")
                .is_file()
        })
    }

    /// What the index knows about `key`, no network.
    pub fn lookup(&self, key: &str) -> Option<Known> {
        let hit = self.index.get(key)?;
        if let Some(why) = hit.get("skipped").and_then(Value::as_str) {
            return Some(Known::Skipped(why.to_owned()));
        }
        let sha = hit.get("sha256").and_then(Value::as_str)?.to_owned();
        let kept = has_object(&self.root, &sha);
        match hit.get("entry").and_then(Value::as_str) {
            Some(entry) if kept && self.entry_exists(entry) => Some(Known::Entry {
                entry: entry.to_owned(),
                sha,
            }),
            _ if kept => Some(Known::Object { sha }),
            _ => None,
        }
    }

    pub fn fetch_url(&mut self, url: &str, options: &FetchOptions) -> FetchResult {
        let (kind, key) = match classify_url(url) {
            Ok(found) => found,
            Err(error) => return FetchResult::for_url(url).failed(error.into()),
        };
        let own = FetchResult::for_url(url).with_source(kind.name());
        if !options.force {
            match self.lookup(&url_key(kind, &key)) {
                Some(Known::Entry { .. }) => return own.skipped("already in the inbox"),
                Some(Known::Skipped(why)) => return own.skipped(why),
                _ => {}
            }
        }
        match resolve(&mut self.web, self.pexels_key.as_deref(), url) {
            Ok(item) => self.fetch_item(&item, options).with_url(url),
            Err(error) => own.failed(error),
        }
    }

    pub fn fetch_item(&mut self, item: &Item, options: &FetchOptions) -> FetchResult {
        let base = FetchResult::for_item(item);
        if let Some(reason) = self.blocked(item) {
            return base.skipped(reason);
        }
        match self.fetch_checked(item, options) {
            Ok(result) => result,
            Err(error) => base.failed(error),
        }
    }

    fn fetch_checked(
        &mut self,
        item: &Item,
        options: &FetchOptions,
    ) -> Result<FetchResult, AgentError> {
        let base = FetchResult::for_item(item);
        let keys = [
            item_key(item),
            format!("url:{}", normalise_url(&item.image_url)),
        ];
        let existing = self.existing_entry(item, &keys[0]);
        if !options.force {
            if let Some(name) = &existing {
                return Ok(base.skipped("already in the inbox").with_name(short(name)));
            }
            if let Some(done) = self.known_result(item, &keys, options)? {
                return Ok(done);
            }
        }
        match self.download(item, options)? {
            download::Stage::Skip { reason, remember } => {
                if reason.starts_with("rejected") {
                    self.note(format!(
                        "skipped rejected {}/{}: {reason}",
                        item.source, item.slug
                    ));
                }
                if remember {
                    for key in &keys {
                        self.index.set(key, json!({ "skipped": reason }))?;
                    }
                }
                Ok(base.skipped(reason))
            }
            download::Stage::Stored {
                sha,
                image_url,
                note,
            } => {
                let name =
                    self.write_entry(item, &sha, Some(&image_url), options, existing.as_deref())?;
                self.link(&keys, &name, &sha)?;
                Ok(base.stored(short(&name), &sha, note))
            }
        }
    }

    /// The entry of this source id when it is still on disk and belongs to the same source.
    fn existing_entry(&self, item: &Item, key: &str) -> Option<String> {
        let entry = self.index.get(key)?.get("entry")?.as_str()?;
        let same_source = entry
            .split_once('/')
            .is_some_and(|(source, _)| source == item.source);
        (same_source && self.entry_exists(entry)).then(|| entry.to_owned())
    }

    /// The answer when the index already knows the item: skipped, or a new entry over an object in the store.
    fn known_result(
        &mut self,
        item: &Item,
        keys: &[String; 2],
        options: &FetchOptions,
    ) -> Result<Option<FetchResult>, AgentError> {
        let base = FetchResult::for_item(item);
        for key in keys {
            let sha = match self.lookup(key) {
                Some(Known::Skipped(why)) => return Ok(Some(base.skipped(why))),
                Some(Known::Entry { sha, .. } | Known::Object { sha }) => sha,
                None => continue,
            };
            if self.rejected.has_sha(&sha) {
                self.note(format!(
                    "skipped rejected {}/{}: same bytes as a rejected image",
                    item.source, item.slug
                ));
                return Ok(Some(
                    base.skipped("rejected: same bytes as a rejected image"),
                ));
            }
            let name = self.write_entry(item, &sha, None, options, None)?;
            self.link(keys, &name, &sha)?;
            let note = "object already in the store, no download";
            return Ok(Some(base.stored(short(&name), &sha, Some(note))));
        }
        Ok(None)
    }

    fn link(&mut self, keys: &[String], name: &str, sha: &str) -> Result<(), AgentError> {
        for key in keys {
            self.index
                .set(key, json!({ "sha256": sha, "entry": name }))?;
        }
        Ok(())
    }

    fn note(&mut self, line: String) {
        self.notes.push(line);
    }
}

/// `<source>/<name>` without the source.
fn short(entry: &str) -> &str {
    entry.split_once('/').map_or(entry, |(_, name)| name)
}
