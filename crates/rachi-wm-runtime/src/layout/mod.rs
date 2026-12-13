//! The service of `rachi-layoutd`: the loop that runs the layout model over a
//! compositor and the `layout.*` requests. Here, not in the tool, so that a
//! client (`rachi layout`) can test against it.

mod apply;
pub mod service;
