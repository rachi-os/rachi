//! `rachi-idle-daemon`: the parts of `rachi-idled`, the idle daemon of a user session (spec 22.1, 19.1 row "Простой").
//!
//! The decisions are `rachi-idle-core`'s. Here are the sources of events (the compositor's
//! `ext-idle-notify-v1`, logind, upower, the user's `power.toml`), the loop and what the actions touch.

pub mod commands;
pub mod logind;
pub mod message;
pub mod runner;
pub mod settings;
pub mod system;
pub mod upower;
pub mod wayland;

pub use message::{Message, Report};
