//! Which compositor stands behind the daemon.
//!
//! The module registry chooses: the enabled `wm.*` module (`selection`),
//! `wm.niri` being built as `BridgeCompositor`, which starts the bridge. The
//! compositor in memory is a test and development switch asked for by name.

use clap::ValueEnum;
use rachi_agent::{AgentError, ids};
use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_wm::bridge::BridgeCompositor;
use rachi_wm::{Compositor, MemCompositor};

use crate::selection::enabled_wm;

const NIRI: &str = "wm.niri";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum DevCompositor {
    /// The compositor in memory, with two workspaces and no windows.
    Mem,
}

impl DevCompositor {
    pub fn build(self) -> Box<dyn Compositor> {
        match self {
            Self::Mem => Box::new(MemCompositor::new()),
        }
    }
}

/// The compositor to serve: the one named for tests, else the one of the
/// enabled module. A compositor whose own `contract()` is not this system's
/// is refused with code 6 as well as a manifest that says so.
pub fn choose(
    dev: Option<DevCompositor>,
    host: &mut impl Host,
    paths: &SystemPaths,
) -> Result<Box<dyn Compositor>, AgentError> {
    if let Some(dev) = dev {
        return Ok(dev.build());
    }
    let address = enabled_wm(host, paths)?;
    let compositor: Box<dyn Compositor> = match address.as_str() {
        NIRI => Box::new(BridgeCompositor::start()?),
        other => {
            return Err(AgentError::new(
                ids::MODULE_UNSUPPORTED,
                format!("{other} has no adapter in this daemon"),
            )
            .detail("module", other));
        }
    };
    compositor.ensure_contract()?;
    Ok(compositor)
}
