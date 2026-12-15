//! The shell layer: what any implementation of the kind `shell` is written against.
//!
//! Nothing here draws; the surface a shell must offer is [`ShellHost`], the
//! topics it listens to are in [`route`], and [`contract`] holds the cases
//! every implementation must pass.

pub mod contract;
mod degrade;
mod effects;
mod host;
mod mem;
mod model;
mod route;

pub use degrade::{Consumer, Degradation, Kept, LOCK_SCENARIOS, degradation};
pub use effects::{
    EffectsEnvironment, Level, Reason, Resolved, effective_theme_transition, resolve_effects,
};
pub use host::{Result, ShellHost};
pub use mem::{Call, MemShellHost};
pub use model::{Desktop, DesktopUpdate, LauncherResult, Notification, OsdEvent, OsdKind};
pub use route::{
    DESKTOP_TOPICS, NOTIFY_EVENT, NOTIFY_STATE, Routed, WM_OUTPUTS, WM_WINDOWS, WM_WORKSPACES,
    route_topic,
};
