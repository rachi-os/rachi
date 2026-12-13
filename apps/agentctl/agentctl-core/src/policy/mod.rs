//! When to switch accounts and to whom, and the settings that steer it.
//!
//! `decide` is pure: it sees snapshots and the clock, never the disk or the
//! network. Autoswitch stays inside one provider; another provider is a
//! target only when the user listed it in `fallback` of `policy.toml`.

mod decision;
mod settings;
mod write;

pub use decision::{AccountSnapshot, Action, Decision, FRESH_TOKEN_MS, decide, exhausted};
pub use settings::{InteractiveMode, OnAllExhausted, Policy};

#[cfg(test)]
mod tests;
