//! One search over many providers.

use crate::frecency::FrecencyStore;
use crate::mode::Query;
use crate::model::Item;
use crate::provider::{Provider, ProviderError};
use crate::rank::rank_items;

/// Most rows a search returns.
pub const MAX_RESULTS: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderFailure {
    pub provider: String,
    pub error: ProviderError,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchOutcome {
    /// Ranked, at most [`MAX_RESULTS`].
    pub items: Vec<Item>,
    /// Providers that failed; their rows are missing, the others are intact.
    pub failures: Vec<ProviderFailure>,
}

/// Asks every provider that serves the query's mode, ranks the union, and reports failures beside it.
pub fn search(
    query: &Query,
    providers: &[&dyn Provider],
    frecency: &FrecencyStore,
    now_ms: u64,
) -> SearchOutcome {
    let mut items = Vec::new();
    let mut failures = Vec::new();
    for provider in providers
        .iter()
        .filter(|provider| provider.modes().contains(&query.mode))
    {
        match provider.query(query) {
            Ok(mut rows) => items.append(&mut rows),
            Err(error) => failures.push(ProviderFailure {
                provider: provider.name().to_owned(),
                error,
            }),
        }
    }
    let mut ranked = rank_items(query, items, frecency, now_ms);
    ranked.truncate(MAX_RESULTS);
    SearchOutcome {
        items: ranked,
        failures,
    }
}
