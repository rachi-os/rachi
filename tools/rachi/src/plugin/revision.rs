//! The revision of the user's place as the `plugin` commands report it.

use std::path::Path;

use rachi_agent::AgentError;
use rachi_plugin::revision::{self, PlaceState, Unknown};

/// The revision a raise would reach: what `--dry-run` reports.
pub fn next_revision(file: &Path) -> Result<u64, AgentError> {
    match revision::read(file) {
        PlaceState::Known(found) => Ok(found.revision + 1),
        PlaceState::Absent | PlaceState::Unknown(Unknown::Corrupt(_)) => Ok(1),
        PlaceState::Unknown(other) => Err(AgentError::internal(format!(
            "the plugin place is unknown: {other:?}"
        ))),
    }
}

/// The revision in the file now, after a real change.
pub fn current_revision(file: &Path) -> Result<u64, AgentError> {
    match revision::read(file) {
        PlaceState::Known(found) => Ok(found.revision),
        other => Err(AgentError::internal(format!(
            "the plugin place is unknown: {other:?}"
        ))),
    }
}
