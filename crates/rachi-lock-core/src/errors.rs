//! The error ids of `rachi lock`.

use rachi_agent::{DetailField, ErrorSpec, ExitCode};

pub const TIMEOUT: ErrorSpec = ErrorSpec {
    id: "lock.timeout",
    code: ExitCode::Failure,
    summary: "The lock did not report `locked` in time; the screen may not be locked",
    details: &[DetailField::required(
        "timeout_ms",
        "How long `rachi lock` waited, in milliseconds",
    )],
};

pub const START_FAILED: ErrorSpec = ErrorSpec {
    id: "lock.start_failed",
    code: ExitCode::Failure,
    summary: "The unit rachi-lock.service could not be started",
    details: &[DetailField::optional(
        "reason",
        "What `systemctl` said, not localised",
    )],
};

/// Every id of the lock, in the order they are published.
pub const ALL: &[ErrorSpec] = &[TIMEOUT, START_FAILED];
