//! `rachi-notifyd`: `org.freedesktop.Notifications` on the session bus over `rachi-notify-core`.
//!
//! The ipc part ([`ipc`]) drives the same [`Daemon`]: `dismiss`, `invoke_action`, `set_dnd`,
//! `clear_history` and the changes it announces.

pub mod change;
pub mod clock;
pub mod daemon;
mod interface;
pub mod ipc;
mod shared;
mod wire;

pub use daemon::{BUS_NAME, Daemon, OBJECT_PATH};
pub use interface::{CAPABILITIES, SPEC_VERSION};
