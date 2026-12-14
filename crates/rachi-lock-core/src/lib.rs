//! `rachi-lock-core`: what the pieces of the lock screen agree on (22.2, ADR-0042 p. 4).
//!
//! - [`topics`] and [`service`]: `lock.sock`, where the lock process says whether the compositor
//!   confirmed the lock (`ext-session-lock-v1` `locked`). It carries state, never a password.
//! - [`lines`]: the text lines between the QML and `rachi-lock-bridge` over anonymous pipes.
//! - [`errors`]: the ids `rachi lock` raises.

pub mod errors;
pub mod lines;
pub mod service;
pub mod topics;

pub use service::{LockService, LockSignal};
