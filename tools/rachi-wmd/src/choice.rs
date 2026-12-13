//! Which compositor stands behind the daemon.
//!
//! Now only the one in memory, and only when it is asked for by name: it is
//! a test and development switch, not a product choice. The niri adapter
//! (`rachi_wm::niri`) joins here as a second variant when its licence
//! question is answered; the module registry then picks it (T19).

use clap::ValueEnum;
use rachi_agent::{AgentError, ids};
use rachi_wm::{Compositor, MemCompositor};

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

/// The compositor to serve, or code 6 when none is asked for: there is no
/// real one yet.
pub fn choose(dev: Option<DevCompositor>) -> Result<Box<dyn Compositor>, AgentError> {
    dev.map(DevCompositor::build).ok_or_else(|| {
        AgentError::new(
            ids::MODULE_UNSUPPORTED,
            "no compositor is built in yet: name one with --dev-compositor",
        )
    })
}
