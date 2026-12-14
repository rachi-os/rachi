//! Summon an application (05.1, `rachi summon <id>`): focus its window if there is one, else start it.
//!
//! The crate is the whole decision and none of the transport. [`entry`] reads the desktop entry,
//! [`exec`] turns its `Exec` line into an argument list without a shell, [`launch`] starts a
//! program, and [`plan`] / [`perform`] join them with the windows of the session ([`Desk`]).

pub mod entry;
pub mod exec;
pub mod launch;
mod summon;

pub use entry::DesktopEntry;
pub use launch::{Launcher, SystemLauncher};
pub use summon::{Action, Desk, Started, perform, plan};
