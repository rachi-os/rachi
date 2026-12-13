//! The keys that tell items apart in `local/index.json`.

use super::address::normalise;
use super::classify::SourceKind;
use super::item::Item;

pub fn normalise_url(url: &str) -> String {
    normalise(url)
}

/// The source's own id of an item.
pub fn item_key(item: &Item) -> String {
    match item.source.as_str() {
        "wallhaven" | "pexels" => item.slug.replacen('-', ":", 1),
        "pinterest" => format!(
            "pinterest:{}",
            item.slug.strip_prefix("pin-").unwrap_or(&item.slug)
        ),
        "zastavok" => format!("zastavok:{}", normalise(&item.page_url)),
        _ => format!("url:{}", normalise(&item.image_url)),
    }
}

/// The key of an address the user passed, known before any request.
pub fn url_key(kind: SourceKind, key: &str) -> String {
    match kind {
        SourceKind::Zastavok => format!("zastavok:{}", normalise(key)),
        SourceKind::Direct => format!("url:{}", normalise(key)),
        other => format!("{}:{key}", other.name()),
    }
}
