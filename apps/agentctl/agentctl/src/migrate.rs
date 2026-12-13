//! `agentctl migrate ccswitch [--dry-run]`: the wiring of the migration in
//! `agentctl-core` to the paths of this machine and the real key opener.

use std::collections::HashMap;
use std::path::PathBuf;

use agentctl_core::keys::key_source;
use agentctl_core::migrate::{CcswitchDir, CredOpener, migrate_ccswitch};
use agentctl_core::paths::Paths;
use agentctl_core::store::Store;
use clap::Subcommand;
use rachi_agent::{AgentError, DryRunFlag, Report};
use serde_json::Value;

#[derive(Subcommand)]
pub enum Command {
    /// Copy the accounts of ccswitch into the agentctl store; changes nothing in ccswitch
    Ccswitch(Arguments),
}

#[derive(clap::Args)]
pub struct Arguments {
    #[command(flatten)]
    dry_run: DryRunFlag,
}

pub fn run(
    command: &Command,
    environment: &HashMap<String, String>,
) -> Result<Report<Value>, AgentError> {
    let Command::Ccswitch(arguments) = command;
    let home = environment
        .get("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| AgentError::invalid_input("HOME is not set"))?;
    let paths = Paths::from_env(environment, &home)?;
    let source = CcswitchDir::from_env(environment, &home);
    let report = migrate_ccswitch(
        &source,
        &Store::new(&paths.data_dir),
        key_source(environment, &paths).as_ref(),
        &CredOpener::from_env(environment),
        arguments.dry_run.dry_run,
    )?;
    let (data, text) = (report.to_value(), report.to_text());
    Ok(if report.has_conflicts() {
        Report::problems(data, text)
    } else {
        Report::ok(data, text)
    })
}
