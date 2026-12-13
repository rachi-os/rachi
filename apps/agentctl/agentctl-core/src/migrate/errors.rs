//! Error ids of the migration.

use rachi_agent::{ErrorSpec, ExitCode};

pub const NO_SOURCE: ErrorSpec = ErrorSpec {
    id: "migrate.no_source",
    code: ExitCode::Failure,
    summary: "There is no ccswitch store to migrate from",
    details: &[],
};

pub const KEY_UNAVAILABLE: ErrorSpec = ErrorSpec {
    id: "migrate.key_unavailable",
    code: ExitCode::AuthRequired,
    summary: "The master key of ccswitch could not be opened (systemd-creds, pkexec)",
    details: &[],
};

pub const PLAIN_KEY_REFUSED: ErrorSpec = ErrorSpec {
    id: "migrate.plain_key_refused",
    code: ExitCode::InvalidInput,
    summary: "master.cred is a plain test key and AGENTCTL_INSECURE_PLAIN_KEY=1 is not set",
    details: &[],
};

pub const KEY_REJECTED: ErrorSpec = ErrorSpec {
    id: "migrate.key_rejected",
    code: ExitCode::Failure,
    summary: "The opened key does not open the check.enc of ccswitch; nothing was written",
    details: &[],
};

pub const KEY_CONFLICT: ErrorSpec = ErrorSpec {
    id: "migrate.key_conflict",
    code: ExitCode::Failure,
    summary: "agentctl already has a different key and a store; nothing was written",
    details: &[],
};

pub const ALL: &[ErrorSpec] = &[
    NO_SOURCE,
    KEY_UNAVAILABLE,
    PLAIN_KEY_REFUSED,
    KEY_REJECTED,
    KEY_CONFLICT,
];
