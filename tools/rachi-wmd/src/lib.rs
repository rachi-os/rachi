//! `rachi-wmd`: the window-manager daemon of a user.
//!
//! It answers the `wm.*` topics of `rachi-ipc` from one compositor that
//! stands behind the `Compositor` trait; nothing here knows which.

pub mod choice;
pub mod relay;
pub mod selection;
pub mod service;
pub mod topics;
