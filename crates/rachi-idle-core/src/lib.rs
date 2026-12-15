//! `rachi-idle-core`: what `rachi-idled` decides, with no I/O (spec 22.1, 19.1 row "Простой").
//!
//! The daemon feeds [`Event`]s into a [`Machine`] and carries out the [`Action`]s it returns. Time never
//! enters here except as the events "idle for N seconds reached" and "activity resumed": the compositor
//! counts the time.

mod machine;
mod settings;

pub use machine::{Action, Event, LockReason, Machine};
pub use settings::{PowerSource, Schedule, Settings, Stage, Timeouts};
