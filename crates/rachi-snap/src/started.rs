//! Which snapshot the running system was started from. The initramfs leaves
//! the answer in one file; everybody who must not change such a system, or
//! who may make it the usual one, reads it here.

use rachi_agent::{ErrorSpec, ExitCode};
use rachi_host::{Host, HostError};
use rachi_paths::SystemPaths;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The error ids of what only a system started from a snapshot can do.
pub mod errors {
    use super::{ErrorSpec, ExitCode};

    pub const NOT_IN_A_SNAPSHOT: ErrorSpec = ErrorSpec {
        id: "snapshot.not_started",
        code: ExitCode::Failure,
        summary: "The system was not started from a snapshot: there is none to confirm",
        details: &[],
    };

    pub const ALL: &[ErrorSpec] = &[NOT_IN_A_SNAPSHOT];
}

/// Why a snapshot was started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// The usual system was started the full number of times in vain.
    Bootcount,
    /// A person chose it in the menu.
    Chosen,
}

/// The content of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Flag {
    pub snapshot: u32,
    pub reason: Reason,
}

/// The snapshot the running system was started from, if it was. A flag that
/// cannot be read is an error: the caller must not take the system for the
/// usual one.
pub fn started_from<H: Host + ?Sized>(
    host: &mut H,
    paths: &SystemPaths,
) -> rachi_host::Result<Option<Flag>> {
    host.read(&paths.snapboot_flag())?
        .map(|json| serde_json::from_slice(&json))
        .transpose()
        .map_err(|cause| HostError::new("read which snapshot was started", cause))
}
