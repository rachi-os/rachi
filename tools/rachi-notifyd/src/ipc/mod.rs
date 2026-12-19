//! The ipc face of the daemon (05.1): the `notify.*` topics of `rachi-ipc` for the shell and the
//! `rachi notify` commands. The shell may be absent or restart; the daemon does not wait for it.

pub mod rights;
pub mod service;
pub mod throttle;
pub mod topics;

pub use service::NotifyService;
