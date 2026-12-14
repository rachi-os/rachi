//! `rachi-notifyd`: `org.freedesktop.Notifications` on the session bus over `rachi-notify-core`.
//!
//! The ipc part (T23) drives the same [`Daemon`]: `dismiss`, `invoke_action` and `with_store`.

pub mod clock;
pub mod daemon;
mod interface;
mod shared;
mod wire;

pub use daemon::{BUS_NAME, Daemon, OBJECT_PATH};
pub use interface::{CAPABILITIES, SPEC_VERSION};
