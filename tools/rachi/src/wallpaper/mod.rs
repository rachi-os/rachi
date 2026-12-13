//! `rachi wallpaper`: the wallpaper repositories. The maintainer commands (`maint`) come with their own task.

mod offline;
mod repo;

use clap::Subcommand;
use rachi_agent::{AgentError, Report, output_schema};
use rachi_wallpaper::VerifyReport;
use serde_json::{Value, json};

#[derive(Subcommand)]
pub enum Command {
    /// Check a clone of a wallpaper repository
    Repo {
        #[command(subcommand)]
        command: repo::Command,
    },
}

pub fn run(command: &Command) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Repo { command } => repo::run(command),
    }
}

pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "repo verify": output_schema::<VerifyReport>(),
        },
    }))
}
