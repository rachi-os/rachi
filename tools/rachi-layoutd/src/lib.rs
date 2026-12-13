//! `rachi-layoutd`: the layout daemon of a user.
//!
//! It feeds the events of one compositor to the pure layout model of
//! `rachi-wm`, applies what the model decides through the `Compositor`
//! trait, remembers floating positions between runs and answers the
//! `layout.*` topics of `rachi-ipc`. Nothing here knows which compositor.
//! The service itself lives in `rachi-wm-runtime`; this crate adds the
//! positions on disk and the program.

pub mod persistence;
pub use rachi_wm::layout::topics;
pub use rachi_wm_runtime::layout::service;
