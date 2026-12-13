//! The inbox entry (`meta.json`) of a stored object.

use rachi_agent::AgentError;
use rachi_wallpaper::Imaging;
use rachi_wallpaper::clock::now_text;
use rachi_wallpaper::entries::{Entry, find_entry, list_entries, text_of, write_entry};
use rachi_wallpaper::names::{build_name, default_subject_words};
use rachi_wallpaper::object_store::object_info;
use serde_json::{Value, json};

use super::web::Web;
use super::{FetchOptions, Fetcher};
use crate::sources::Item;

fn full_name(entry: &Entry) -> String {
    format!(
        "{}/{}",
        text_of(entry, "source").unwrap_or_default(),
        text_of(entry, "name").unwrap_or_default()
    )
}

/// Empty values (`null`, `""`, `[]`, `{}`, `false`, `0`) do not go into the entry.
fn is_empty_value(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(flag) => !flag,
        Value::Number(number) => number.as_f64() == Some(0.0),
        Value::String(text) => text.is_empty(),
        Value::Array(list) => list.is_empty(),
        Value::Object(map) => map.is_empty(),
    }
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    /// Writes the entry of `item` for the object `sha`; returns its `<source>/<name>`. `reuse` keeps the name of
    /// an entry fetched again.
    pub(super) fn write_entry(
        &self,
        item: &Item,
        sha: &str,
        image_url: Option<&str>,
        options: &FetchOptions,
        reuse: Option<&str>,
    ) -> Result<String, AgentError> {
        let info = object_info(&self.root, sha).unwrap_or_default();
        let entries = list_entries(&self.root);
        let mut genre = options.genre.clone();
        let name = match reuse.and_then(|entry| entry.split_once('/')) {
            Some((_, name)) => {
                genre = genre.or_else(|| {
                    let found = entries
                        .iter()
                        .find(|entry| Some(full_name(entry).as_str()) == reuse);
                    found.and_then(|entry| text_of(entry, "genre").map(str::to_owned))
                });
                name.to_owned()
            }
            None => self.fresh_name(item, genre.as_deref(), &entries),
        };
        let mine = format!("{}/{name}", item.source);
        let mut siblings: Vec<String> = entries
            .iter()
            .filter(|entry| text_of(entry, "sha256") == Some(sha) && full_name(entry) != mine)
            .map(full_name)
            .collect();
        siblings.sort();
        let pick = |key: &str| info.get(key).cloned().unwrap_or(Value::Null);
        let mut meta = Entry::new();
        for (key, value) in [
            ("source", json!(item.source)),
            ("name", json!(name)),
            ("slug", json!(item.slug)),
            ("page_url", json!(item.page_url)),
            ("image_url", json!(image_url.unwrap_or(&item.image_url))),
            ("outbound_link", json!(item.outbound_link)),
            ("title", json!(item.title)),
            ("author", json!(item.author)),
            ("width", pick("width")),
            ("height", pick("height")),
            ("bytes", pick("bytes")),
            ("sha256", json!(sha)),
            ("ext", pick("ext")),
            ("ahash", pick("ahash")),
            ("fetched_at", json!(now_text())),
            ("licence", json!(item.licence)),
        ] {
            meta.insert(key.to_owned(), value);
        }
        if let Some(genre) = &genre {
            meta.insert("genre".into(), json!(genre));
        }
        if !siblings.is_empty() {
            meta.insert("also_from".into(), json!(siblings));
        }
        for (key, value) in &item.extra {
            if !is_empty_value(value) {
                meta.insert(key.clone(), value.clone());
            }
        }
        write_entry(&self.root, &meta)?;
        for sibling in &siblings {
            self.link_sibling(sibling, &mine)?;
        }
        Ok(mine)
    }

    fn fresh_name(&self, item: &Item, genre: Option<&str>, entries: &[Entry]) -> String {
        let tags: Vec<&str> = item
            .extra
            .get("tags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let anime = item.extra.get("category").and_then(Value::as_str) == Some("anime");
        let prefix = if anime {
            "anime"
        } else {
            genre.unwrap_or(&item.source)
        };
        let existing: Vec<String> = entries
            .iter()
            .filter_map(|entry| text_of(entry, "name").map(str::to_owned))
            .collect();
        let words = default_subject_words(Some(&item.title), &tags);
        build_name(prefix, &words, &existing)
    }

    /// Tells the entry `sibling` that `mine` has the same bytes.
    fn link_sibling(&self, sibling: &str, mine: &str) -> Result<(), AgentError> {
        let Some(mut other) = find_entry(&self.root, sibling) else {
            return Ok(());
        };
        let mut known: Vec<String> = other
            .get("also_from")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect();
        if known.iter().any(|name| name == mine) {
            return Ok(());
        }
        known.push(mine.to_owned());
        known.sort();
        other.insert("also_from".into(), json!(known));
        write_entry(&self.root, &other)
    }
}
