//! Wallhaven: the search address, the wallpaper detail and the search answer.

use rachi_wallpaper::Query;
use serde_json::Value;

use super::address::form_query;
use super::item::{Item, not_found};
use crate::error::HttpError;

pub const WALLHAVEN_API: &str = "https://wallhaven.cc/api/v1";

pub fn wallhaven_detail_url(id: &str) -> String {
    format!("{WALLHAVEN_API}/w/{id}")
}

/// A search. Only safe-for-work results are ever asked for (`purity=100`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallhavenSearch {
    pub query: String,
    pub atleast: Option<String>,
    pub ratios: Option<String>,
    pub sorting: String,
    pub general: bool,
    pub anime: bool,
    pub ai_art: bool,
}

impl WallhavenSearch {
    pub fn for_query(query: &Query) -> Self {
        Self {
            query: query.q.clone(),
            atleast: query.atleast.clone(),
            ratios: query.ratios.clone(),
            sorting: query.sorting.clone(),
            general: query.general,
            anime: query.anime,
            ai_art: query.ai_art,
        }
    }

    pub fn url(&self, page: u32) -> String {
        let categories = format!("{}{}0", u8::from(self.general), u8::from(self.anime));
        let mut pairs = vec![
            ("q", self.query.clone()),
            ("categories", categories),
            ("purity", "100".to_owned()),
            ("sorting", self.sorting.clone()),
            ("order", "desc".to_owned()),
            ("page", page.to_string()),
        ];
        if let Some(atleast) = self.atleast.as_ref().filter(|text| !text.is_empty()) {
            pairs.push(("atleast", atleast.clone()));
        }
        if let Some(ratios) = self.ratios.as_ref().filter(|text| !text.is_empty()) {
            pairs.push(("ratios", ratios.clone()));
        }
        if self.ai_art {
            pairs.push(("ai_art_filter", "0".to_owned()));
        }
        format!("{WALLHAVEN_API}/search?{}", form_query(&pairs))
    }
}

fn number(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Number(number) => number.as_u64().and_then(|found| u32::try_from(found).ok()),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn text(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

pub fn parse_wallhaven_wallpaper(payload: &Value) -> Result<Item, HttpError> {
    let data = payload.get("data").filter(|data| data.is_object());
    let (Some(data), Some(path)) = (data, data.and_then(|data| text(data.get("path")))) else {
        return Err(not_found("wallhaven", "Wallhaven answer has no wallpaper"));
    };
    if path.is_empty() {
        return Err(not_found("wallhaven", "Wallhaven answer has no wallpaper"));
    }
    let id = text(data.get("id"))
        .ok_or_else(|| not_found("wallhaven", "Wallhaven wallpaper has no id"))?;
    let tags: Vec<Value> = data
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tag| text(tag.get("name")).filter(|name| !name.is_empty()))
        .map(Value::String)
        .collect();
    let page_url = text(data.get("url"))
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| format!("https://wallhaven.cc/w/{id}"));
    let mut item = Item::new("wallhaven", format!("wallhaven-{id}"), page_url, path);
    item.title = format!("Wallhaven {id}");
    item.author = data
        .get("uploader")
        .and_then(|uploader| text(uploader.get("username")));
    item.outbound_link = text(data.get("source")).filter(|link| !link.is_empty());
    item.width = number(data.get("dimension_x"));
    item.height = number(data.get("dimension_y"));
    item.extra.insert("tags".into(), Value::Array(tags));
    item.extra.insert(
        "category".into(),
        data.get("category").cloned().unwrap_or(Value::Null),
    );
    item.extra.insert(
        "purity".into(),
        data.get("purity").cloned().unwrap_or(Value::Null),
    );
    Ok(item)
}

/// `(ids, last page)` of a search answer.
pub fn parse_wallhaven_search(payload: &Value) -> Result<(Vec<String>, u32), HttpError> {
    let entries = payload
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| not_found("wallhaven", "Wallhaven search answer has no data"))?;
    let ids = entries
        .iter()
        .filter_map(|entry| text(entry.get("id")).filter(|id| !id.is_empty()))
        .collect();
    let last_page = number(payload.get("meta").and_then(|meta| meta.get("last_page")))
        .filter(|page| *page > 0)
        .unwrap_or(1);
    Ok((ids, last_page))
}
