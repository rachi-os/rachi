//! `rachi-launcherd`: the launcher daemon of a user. It runs the providers of `rachi-launcher-core`
//! (apps, windows, calculator, files) on workers with a deadline and speaks the `launcher.*` topics.

pub mod engine;
pub mod ipc;
pub mod providers;
