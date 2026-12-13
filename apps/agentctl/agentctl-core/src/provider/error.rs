//! Error ids of providers and the constructors adapters share.

use std::path::Path;

use rachi_agent::{AgentError, ErrorSpec, ExitCode, ids};

pub mod errors {
    use super::{ErrorSpec, ExitCode};

    pub const NOT_SIGNED_IN: ErrorSpec = ErrorSpec {
        id: "provider.not_signed_in",
        code: ExitCode::Failure,
        summary: "The provider's own tool is not signed in",
        details: &[],
    };

    pub const UNREADABLE_FILE: ErrorSpec = ErrorSpec {
        id: "provider.unreadable_file",
        code: ExitCode::Failure,
        summary: "A provider's file is not valid and was left untouched",
        details: &[],
    };

    pub const ALL: &[ErrorSpec] = &[NOT_SIGNED_IN, UNREADABLE_FILE];
}

pub fn not_signed_in(provider: &str) -> AgentError {
    AgentError::new(
        errors::NOT_SIGNED_IN,
        format!("{provider} is not signed in"),
    )
}

/// A file that is not the JSON object it must be; it is not rewritten, so the
/// user's other data is not lost.
pub fn unreadable_file(path: &Path, reason: &str) -> AgentError {
    AgentError::new(
        errors::UNREADABLE_FILE,
        format!("{} {reason}; not touching it", path.display()),
    )
}

/// The provider lacks the capability `cap`.
pub fn unsupported(provider: &str, cap: &str) -> AgentError {
    AgentError::new(
        ids::MODULE_UNSUPPORTED,
        format!("{provider} does not support {cap}"),
    )
    .detail("module", format!("provider.{provider}"))
    .detail("cap", cap)
}
