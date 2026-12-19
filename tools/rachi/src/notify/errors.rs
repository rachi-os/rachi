//! The error ids of `rachi notify send`.

use rachi_agent::{DetailField, ErrorSpec, ExitCode};

pub const NO_SERVER: ErrorSpec = ErrorSpec {
    id: "notify.no_server",
    code: ExitCode::Unsupported,
    summary: "No notification server is on the session bus, so there is nobody to show the notification",
    details: &[DetailField::optional(
        "reason",
        "Why the bus gave no server, not localised",
    )],
};

/// Every id of `rachi notify send`, in the order they are published.
pub const ALL: &[ErrorSpec] = &[NO_SERVER];
