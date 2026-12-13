//! The core of agentctl: what every provider shares. Nothing here knows a
//! provider by name; adapters live in `agentctl-providers`.

pub mod crypto;
mod fsutil;
pub mod paths;
pub mod store;
