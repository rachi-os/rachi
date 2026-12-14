//! The ipc face of the daemon (05.1): the `launcher.*` topics for the shell.

pub mod rights;
pub mod service;
pub mod topics;

pub use service::LauncherService;
