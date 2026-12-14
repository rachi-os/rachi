//! The provider trait: the `launcher-provider` extension point (05.3) seen from Rust.

use std::fmt;

use crate::mode::{Mode, Query};
use crate::model::Item;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderError {
    /// The source is not there now (service down, no permission); the shell may show a hint.
    Unavailable(String),
    /// The provider tried and failed.
    Failed(String),
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(formatter, "unavailable: {reason}"),
            Self::Failed(reason) => write!(formatter, "failed: {reason}"),
        }
    }
}

impl std::error::Error for ProviderError {}

/// A source of rows. `query` is synchronous and must not touch the clock or the network of its own
/// accord. A slow provider (files, a remote source) is not made async here: `rachi-launcherd` (T25)
/// runs each provider on its own worker, passes it the query, drops the answer of a query that a newer
/// one replaced, and ranks each answer as it arrives with [`crate::rank_items`]; a provider that
/// misses the deadline is reported as [`ProviderError::Unavailable`] and the others are not held.
pub trait Provider {
    /// Stable name, shown in failure reports.
    fn name(&self) -> &str;

    /// The modes this provider answers. `Mode::Default` means "also answer text without a prefix".
    fn modes(&self) -> &[Mode];

    /// Candidate rows for the query; the provider filters by `query.text`, the search ranks.
    fn query(&self, query: &Query) -> Result<Vec<Item>, ProviderError>;
}
