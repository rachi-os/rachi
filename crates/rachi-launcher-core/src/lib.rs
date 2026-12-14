//! The launcher without a runtime: prefix modes, the provider trait, ranking with frecency and the
//! merge of providers.
//!
//! `rachi-launcherd` (T25) runs the providers and speaks the `launcher.*` topics; this crate has no
//! async runtime, no IPC and no clock of its own: every call that depends on time takes `now_ms`.

mod frecency;
mod mode;
mod model;
mod provider;
mod rank;
mod search;

pub use frecency::{DEFAULT_FRECENCY_BOUND, FrecencyError, FrecencyStore, HALF_LIFE};
pub use mode::{Mode, Query};
pub use model::{Item, ItemKind};
pub use provider::{Provider, ProviderError};
pub use rank::{MAX_FRECENCY_BONUS, MatchQuality, rank_items, score};
pub use search::{MAX_RESULTS, ProviderFailure, SearchOutcome, search};
