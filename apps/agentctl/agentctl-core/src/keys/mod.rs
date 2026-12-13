//! Where the master key lives (ADR-0011). The key is never written next to
//! the store it opens: in a session it is an item of the Secret Service
//! (gnome-keyring); a plain file exists only for tests and development and
//! only when the environment asks for it explicitly.

mod keyring;
mod plain;

use std::collections::HashMap;

use rachi_agent::{AgentError, ErrorSpec, ExitCode};

use crate::crypto::Key;
use crate::paths::Paths;

pub use keyring::SecretServiceKey;
pub use plain::PlainFileKey;

/// Error ids of the key sources.
pub mod errors {
    use super::{ErrorSpec, ExitCode};

    pub const NO_SECRET_SERVICE: ErrorSpec = ErrorSpec {
        id: "keys.no_secret_service",
        code: ExitCode::Failure,
        summary: "No Secret Service on the session bus: gnome-keyring must run in the session",
        details: &[],
    };

    pub const LOCKED: ErrorSpec = ErrorSpec {
        id: "keys.locked",
        code: ExitCode::Failure,
        summary: "The keyring is locked and was not unlocked",
        details: &[],
    };

    pub const ALL: &[ErrorSpec] = &[NO_SECRET_SERVICE, LOCKED];
}

/// A place that keeps the master key.
pub trait KeySource {
    /// The stored key; `None` when no key was stored yet.
    fn load(&self) -> Result<Option<Key>, AgentError>;

    /// Stores `key`, replacing a key stored before.
    fn store(&self, key: &Key) -> Result<(), AgentError>;

    /// Deletes the stored key; nothing stored is not an error.
    fn remove(&self) -> Result<(), AgentError>;
}

/// The key source for this environment: the plain file when
/// `AGENTCTL_INSECURE_PLAIN_KEY=1` (tests, development), else the Secret
/// Service.
pub fn key_source(env: &HashMap<String, String>, paths: &Paths) -> Box<dyn KeySource> {
    match PlainFileKey::from_env(env, &paths.data_dir) {
        Some(plain) => Box::new(plain),
        None => Box::new(SecretServiceKey),
    }
}

#[cfg(test)]
mod tests;
