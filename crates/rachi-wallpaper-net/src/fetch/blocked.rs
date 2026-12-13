//! What is known before any image request: the owner's rejections and the content filter.

use rachi_wallpaper::is_vertical;
use serde_json::Value;

use super::Fetcher;
use super::web::Web;
use crate::sources::Item;
use rachi_wallpaper::Imaging;

fn tags_of(item: &Item) -> Vec<String> {
    item.extra
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tag| tag.as_str().map(str::to_owned))
        .collect()
}

impl<Network: Web, Tool: Imaging> Fetcher<Network, Tool> {
    /// Why the item must not be downloaded, else `None`; no request is needed to know.
    pub(super) fn blocked(&mut self, item: &Item) -> Option<String> {
        let label = format!("{}/{}", item.source, item.slug);
        if self.rejected.has_slug(&item.source, &item.slug) {
            self.note(format!("skipped rejected {label}"));
            return Some("rejected".to_owned());
        }
        let tags = tags_of(item);
        let reason = if let Some(hit) = self.filter.excluded_tag(&tags) {
            format!("filtered: tag '{}' matches '{}'", hit.tag, hit.word)
        } else if let Some(tag) = self.filter.excluded_exact_tag(&tags) {
            format!("filtered: tag '{tag}'")
        } else if let Some(word) = self
            .filter
            .excluded_name_word(&format!("{} {} {}", item.title, item.slug, item.page_url))
        {
            format!("filtered: word '{word}'")
        } else if let (Some(width), Some(height)) = (item.width, item.height)
            && width > 0
            && is_vertical(width, height)
        {
            format!("filtered: vertical {width}x{height}")
        } else {
            return None;
        };
        self.note(format!("skipped by filter {label}: {reason}"));
        Some(reason)
    }
}
