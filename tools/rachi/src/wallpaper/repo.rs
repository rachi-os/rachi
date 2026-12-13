//! `rachi wallpaper repo verify`: the checks of `wall verify` against a local clone.

use std::path::PathBuf;

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, ExitCode, Report};
use rachi_wallpaper::{Checks, get_store, run_verify};
use serde_json::Value;

use super::offline::{NoNetwork, sample_unavailable};

#[derive(Subcommand)]
pub enum Command {
    /// Check the licences, release digests or a sample of sources of a clone
    ///
    /// `--releases` and `--sample` need the network reader, which comes with
    /// `rachi-wallpaper-net`; until then they end with `net.unavailable`.
    Verify(Verify),
}

#[derive(Args)]
pub struct Verify {
    /// The store to check; by default the public one
    store: Option<String>,
    /// Check the licence of every entry against the store's policy
    #[arg(long)]
    licences: bool,
    /// Compare each sha256 with the digest of its release asset (needs the network crate)
    #[arg(long)]
    releases: bool,
    /// Download this many random sources and compare their hashes (needs the network crate)
    #[arg(long, value_name = "N")]
    sample: Option<usize>,
    /// The seed of the random choice of `--sample`
    #[arg(long, value_name = "S")]
    seed: Option<u64>,
    /// The clone to check; by default the current directory
    #[arg(long, value_name = "DIR")]
    clone: Option<PathBuf>,
}

pub fn run(command: &Command) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Verify(arguments) => verify(arguments),
    }
}

fn verify(arguments: &Verify) -> Result<Report<Value>, AgentError> {
    let root = match &arguments.clone {
        Some(path) => path.clone(),
        None => std::env::current_dir().map_err(AgentError::internal)?,
    };
    let store = get_store(&root, arguments.store.as_deref())?;
    let checks = Checks {
        licences: arguments.licences,
        releases: arguments.releases,
        sample: arguments.sample,
        seed: arguments.seed,
    };
    let report = run_verify(&root, &store, checks, &NoNetwork, &NoNetwork)?;
    let data = serde_json::to_value(&report).map_err(AgentError::internal)?;
    match report.exit_code() {
        ExitCode::Ok => Ok(Report::ok(data, report.to_text())),
        ExitCode::ProblemsFound => Ok(Report::problems(data, report.to_text())),
        _ => Err(sample_unavailable()),
    }
}
