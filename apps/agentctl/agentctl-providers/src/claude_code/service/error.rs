//! Error ids of the service.

use rachi_agent::{AgentError, ErrorSpec, ExitCode};

pub mod errors {
    use super::{ErrorSpec, ExitCode};

    pub const LOCKED: ErrorSpec = ErrorSpec {
        id: "service.locked",
        code: ExitCode::Failure,
        summary: "The service holds no master key: unlock it first",
        details: &[],
    };

    pub const NO_SESSION: ErrorSpec = ErrorSpec {
        id: "service.no_session",
        code: ExitCode::InvalidInput,
        summary: "There is no such conversation",
        details: &[],
    };

    pub const ALL: &[ErrorSpec] = &[LOCKED, NO_SESSION];
}

pub(super) fn locked() -> AgentError {
    AgentError::new(errors::LOCKED, "agentctl is locked: run `agentctl unlock`")
}

pub(super) fn no_session(session_id: &str) -> AgentError {
    AgentError::new(errors::NO_SESSION, format!("no session {session_id}"))
}
