//! Ranking: how well the title matches the text, plus a bounded bonus for frecency.

use crate::frecency::FrecencyStore;
use crate::mode::Query;
use crate::model::Item;

/// Case-insensitive match of the query text against a title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchQuality {
    /// Not found in the title (the provider matched on something else, e.g. the subtitle, or the
    /// text is an expression for the calculator).
    None,
    Substring,
    WordStart,
    Prefix,
}

impl MatchQuality {
    pub fn of(title: &str, text: &str) -> Self {
        let title = title.to_lowercase();
        let text = text.to_lowercase();
        if text.is_empty() || title.starts_with(&text) {
            return Self::Prefix;
        }
        let at_word_start = title.match_indices(&text).any(|(index, _)| {
            title[..index]
                .chars()
                .next_back()
                .is_some_and(|before| !before.is_alphanumeric())
        });
        if at_word_start {
            Self::WordStart
        } else if title.contains(&text) {
            Self::Substring
        } else {
            Self::None
        }
    }

    fn weight(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Substring => 1.0,
            Self::WordStart => 2.0,
            Self::Prefix => 3.0,
        }
    }
}

/// The frecency bonus never exceeds this, so a much-used substring hit can pass a word-start hit
/// but cannot pass a prefix hit that was never used by more than one step of quality.
pub const MAX_FRECENCY_BONUS: f64 = 1.5;

/// `quality weight (0..3) + min(1.5, 0.5 * ln(1 + frecency))`.
pub fn score(item: &Item, query: &Query, frecency: &FrecencyStore, now_ms: u64) -> f64 {
    let quality = MatchQuality::of(&item.title, &query.text).weight();
    let bonus = (0.5 * frecency.score(&item.action_id, now_ms).ln_1p()).min(MAX_FRECENCY_BONUS);
    quality + bonus
}

/// Best first; equal scores by title, then action id, so the order is the same on every run.
pub fn rank_items(
    query: &Query,
    mut items: Vec<Item>,
    frecency: &FrecencyStore,
    now_ms: u64,
) -> Vec<Item> {
    let mut scored: Vec<(f64, Item)> = items
        .drain(..)
        .map(|item| (score(&item, query, frecency, now_ms), item))
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| left.1.title.cmp(&right.1.title))
            .then_with(|| left.1.action_id.cmp(&right.1.action_id))
    });
    scored.into_iter().map(|(_, item)| item).collect()
}
