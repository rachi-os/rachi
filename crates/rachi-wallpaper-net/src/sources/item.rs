//! The result of reading one page: what a source says about one image.

use serde_json::{Map, Value};

use crate::error::{ErrorKind, HttpError};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub source: String,
    pub slug: String,
    pub page_url: String,
    pub image_url: String,
    pub title: String,
    pub author: Option<String>,
    pub licence: String,
    pub outbound_link: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fallback_urls: Vec<String>,
    pub extra: Map<String, Value>,
}

impl Item {
    pub fn new(source: &str, slug: String, page_url: String, image_url: String) -> Self {
        Self {
            source: source.to_owned(),
            slug,
            page_url,
            image_url,
            licence: "unknown".to_owned(),
            ..Self::default()
        }
    }
}

/// The page or answer has nothing usable: skip this address and go on.
pub fn not_found(url: &str, reason: impl std::fmt::Display) -> HttpError {
    HttpError::new(ErrorKind::NotFound, url, reason)
}

/// Lower case, runs of other characters become one `-`, cut to `limit`; `fallback` when nothing is left.
pub fn slugify(text: &str, fallback: &str, limit: usize) -> String {
    let mut slug = String::new();
    for character in text.to_lowercase().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            slug.push(character);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-');
    let cut: String = trimmed.chars().take(limit).collect();
    let cut = cut.trim_matches('-');
    if cut.is_empty() {
        fallback.to_owned()
    } else {
        cut.to_owned()
    }
}
