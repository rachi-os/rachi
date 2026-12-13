//! Error ids of the store and the conversions that build them.

use std::fmt::Display;

use rachi_agent::{AgentError, DetailField, ErrorSpec, ExitCode};

use super::id::AccountId;

pub mod errors {
    use super::{DetailField, ErrorSpec, ExitCode};

    pub const NOT_INITIALIZED: ErrorSpec = ErrorSpec {
        id: "store.not_initialized",
        code: ExitCode::Failure,
        summary: "The store has no key check yet: run `agentctl init` first (or `agentctl migrate ccswitch` to bring ccswitch accounts)",
        details: &[],
    };

    pub const NOT_FOUND: ErrorSpec = ErrorSpec {
        id: "store.not_found",
        code: ExitCode::InvalidInput,
        summary: "There is no such account",
        details: &[
            DetailField::required("provider", "The provider that was asked"),
            DetailField::required("name", "The account name that was not found"),
        ],
    };

    pub const ALL: &[ErrorSpec] = &[NOT_INITIALIZED, NOT_FOUND];
}

/// The store has no key check yet.
pub fn not_initialized() -> AgentError {
    AgentError::new(
        errors::NOT_INITIALIZED,
        "the store is not initialized: run `agentctl init` first (or `agentctl migrate ccswitch` to bring ccswitch accounts)",
    )
}

/// There is no such account.
pub fn not_found(id: &AccountId) -> AgentError {
    AgentError::new(
        errors::NOT_FOUND,
        format!("no account {} for provider {}", id.name(), id.provider()),
    )
    .detail("provider", id.provider())
    .detail("name", id.name())
}

pub(crate) fn already_exists(id: &AccountId) -> AgentError {
    AgentError::invalid_input(format!(
        "account {} of provider {} already exists",
        id.name(),
        id.provider()
    ))
    .detail("argument", "name")
    .detail("value", id.name())
}

pub(crate) fn io_failure(context: &str, cause: impl Display) -> AgentError {
    AgentError::internal(format!("{context}: {cause}"))
}
