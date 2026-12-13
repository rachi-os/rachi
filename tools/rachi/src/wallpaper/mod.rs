//! `rachi wallpaper`: the wallpaper repositories and the maintainer commands on their local store (`maint`).

mod add;
mod crawl;
mod download;
mod maint;
mod network;
mod publish;
mod pull;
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
    /// Maintainer commands on the local store of a clone (no network)
    Maint(maint::Maint),
}

pub fn run(command: &Command) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Repo { command } => repo::run(command),
        Command::Maint(arguments) => maint::run(arguments),
    }
}

pub fn schema() -> Result<Value, AgentError> {
    let mut commands = json!({
        "repo verify": output_schema::<VerifyReport>(),
    });
    if let (Some(all), Value::Object(maint)) = (commands.as_object_mut(), maint::schema()) {
        all.extend(maint);
    }
    Ok(json!({ "commands": commands }))
}
