//! The enabled implementation of kind `shell` and what it declares: the host a plugin is held against.

use rachi_caps::CapSet;
use rachi_host::Host;
use rachi_module::enabled::Enabled;
use rachi_module::manifest::Kind;
use rachi_module::registry::Registry;
use rachi_paths::{SystemPaths, UserPaths};

use crate::bar::caps_of;
use rachi_agent::AgentError;

pub struct ShellHost {
    pub address: String,
    pub caps: CapSet,
}

/// `None` is the empty state (ADR-0042 p. 6): no shell is enabled.
pub fn enabled_shell(
    host: &mut impl Host,
    system: &SystemPaths,
    user: Option<&UserPaths>,
) -> Result<Option<ShellHost>, AgentError> {
    let registry = Registry::read(host, system)?;
    let enabled = match user {
        Some(user) => Enabled::read(host, system, user)?,
        None => Enabled::system_only(host, system)?,
    };
    Ok(registry
        .enabled_of_kind(&enabled, Kind::Shell)
        .map(|installed| ShellHost {
            address: installed.manifest.address(),
            caps: caps_of(installed),
        }))
}
