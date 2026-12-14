//! `rachi-wmd`: the window-manager daemon of a user.
//!
//! It answers the `wm.*` topics of `rachi-ipc` from one compositor that
//! stands behind the `Compositor` trait; nothing here knows which.

pub use rachi_wm_runtime::{choice, relay, selection};

pub mod layoutd;
pub mod rights;
pub mod service;
pub mod supervise;
pub mod topics;
