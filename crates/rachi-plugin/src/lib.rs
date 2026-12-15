//! `rachi-plugin`: plugins of the shell and the model of their `manifest.json`.

pub mod admission;
pub mod change;
pub mod denials;
pub mod enabled;
pub mod errors;
pub mod gate;
pub mod generations;
pub mod host;
pub mod identity;
pub mod install;
pub mod installed;
pub mod ipc_gate;
pub mod loads;
pub mod manifest;
pub mod negative_tests;
pub mod pending;
pub mod permissions;
pub mod polkit_gate;
pub mod qml;
pub mod receipt;
pub mod revision;
pub mod scaffold;
pub mod service;
pub mod system;
pub mod validate;
