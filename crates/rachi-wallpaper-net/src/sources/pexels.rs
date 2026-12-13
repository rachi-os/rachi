//! Pexels: the API key from the environment, a photo and a search answer.

use std::fmt;

use rachi_agent::{AgentError, ids};
use serde_json::Value;

use super::address::form_query;
use super::item::{Item, not_found};
use crate::error::HttpError;

pub const PEXELS_KEY_VARIABLE: &str = "PEXELS_API_KEY";
pub const PEXELS_LICENCE: &str = "Pexels License";
pub const PEXELS_API: &str = "https://api.pexels.com/v1";

/// The key of the Pexels API. It is only ever sent as the `Authorization` header; `Debug` hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct PexelsKey(String);

impl fmt::Debug for PexelsKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PexelsKey(…)")
    }
}

impl PexelsKey {
    /// From `PEXELS_API_KEY`; not set or empty is `auth.required` (exit 3).
    pub fn from_env() -> Result<Self, AgentError> {
        Self::from_value(std::env::var(PEXELS_KEY_VARIABLE).ok())
    }

    pub fn from_value(value: Option<String>) -> Result<Self, AgentError> {
        match value.map(|text| text.trim().to_owned()) {
            Some(key) if !key.is_empty() => Ok(Self(key)),
            _ => Err(AgentError::new(
                ids::AUTH_REQUIRED,
                format!(
                    "set {PEXELS_KEY_VARIABLE} (a free key from the Pexels API page) to use Pexels"
                ),
            )
            .detail("action", "pexels")
            .detail("reason", "no_key")),
        }
    }

    pub fn header(&self) -> (&'static str, &str) {
        ("Authorization", &self.0)
    }
}

pub fn pexels_photo_url(photo_id: &str) -> String {
    format!("{PEXELS_API}/photos/{photo_id}")
}

pub fn pexels_search_url(query: &str, page: u32) -> String {
    let pairs = [
        ("query", query.to_owned()),
        ("orientation", "landscape".to_owned()),
        ("size", "large".to_owned()),
        ("per_page", "40".to_owned()),
        ("page", page.to_string()),
    ];
    format!("{PEXELS_API}/search?{}", form_query(&pairs))
}

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|found| !found.is_empty())
}

fn number(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|found| u32::try_from(found).ok())
}

fn title_from_url(page_url: &str) -> String {
    let trimmed = page_url.trim_end_matches('/');
    let Some((_, last)) = trimmed.rsplit_once("/photo/") else {
        return String::new();
    };
    let Some((words, digits)) = last.rsplit_once('-') else {
        return String::new();
    };
    if digits.is_empty() || !digits.chars().all(|character| character.is_ascii_digit()) {
        return String::new();
    }
    let spaced = words.replace('-', " ");
    let mut characters = spaced.trim().chars();
    characters.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(characters.flat_map(char::to_lowercase))
            .collect()
    })
}

pub fn parse_pexels_photo(payload: &Value) -> Result<Item, HttpError> {
    let source = payload
        .get("src")
        .filter(|source| source.is_object())
        .ok_or_else(|| not_found("pexels", "Pexels answer has no photo"))?;
    let image_url = text(source.get("original"))
        .or_else(|| text(source.get("large2x")))
        .ok_or_else(|| not_found("pexels", "Pexels photo has no original URL"))?;
    let photo_id = match payload.get("id") {
        Some(Value::Number(found)) => found.to_string(),
        Some(Value::String(found)) => found.clone(),
        _ => return Err(not_found("pexels", "Pexels photo has no id")),
    };
    let page_url = text(payload.get("url"))
        .unwrap_or_else(|| format!("https://www.pexels.com/photo/{photo_id}/"));
    let title = text(payload.get("alt"))
        .map(|alt| alt.trim().to_owned())
        .filter(|alt| !alt.is_empty())
        .unwrap_or_else(|| {
            Some(title_from_url(&page_url))
                .filter(|found| !found.is_empty())
                .unwrap_or_else(|| format!("Pexels {photo_id}"))
        });
    let mut item = Item::new("pexels", format!("pexels-{photo_id}"), page_url, image_url);
    item.title = title;
    item.author = text(payload.get("photographer"));
    item.licence = PEXELS_LICENCE.to_owned();
    item.width = number(payload.get("width"));
    item.height = number(payload.get("height"));
    item.extra.insert(
        "author_url".into(),
        payload
            .get("photographer_url")
            .cloned()
            .unwrap_or(Value::Null),
    );
    Ok(item)
}

pub fn parse_pexels_search(payload: &Value) -> Result<Vec<Item>, HttpError> {
    payload
        .get("photos")
        .and_then(Value::as_array)
        .ok_or_else(|| not_found("pexels", "Pexels search answer has no photos"))?
        .iter()
        .map(parse_pexels_photo)
        .collect()
}
