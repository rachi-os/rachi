//! `rachi-layoutd`: the layout daemon of a user.
//!
//! It feeds the events of one compositor to the pure layout model of
//! `rachi-wm`, applies what the model decides through the `Compositor`
//! trait, remembers floating positions between runs and answers the
//! `layout.*` topics of `rachi-ipc`. Nothing here knows which compositor.

pub mod apply;
pub mod persistence;
pub mod service;
pub mod topics;
