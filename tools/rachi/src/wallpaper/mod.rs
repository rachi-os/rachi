//! `rachi wallpaper`: the wallpaper repositories and the maintainer commands on their local store (`maint`).

mod add;
mod crawl;
mod download;
mod gh_plan;
mod maint;
mod network;
mod publish;
mod pull;
mod repo;
mod repo_add;
mod repo_copy;
mod repo_file;
mod repo_follow;
mod repo_list;
mod repo_new;
mod repo_remove;
mod repo_sync;
mod repo_user;
mod repo_verify_remote;

use clap::Subcommand;
use rachi_agent::{AgentError, Report, output_schema};
use rachi_wallpaper::VerifyReport;
use rachi_wallpaper::repos::ReposFile;
use schemars::schema_for;
use serde_json::{Value, json};

use crate::Environment;

#[derive(Subcommand)]
pub enum Command {
    /// The wallpaper repositories you follow, and the checks of a clone of one
    Repo {
        #[command(subcommand)]
        command: repo::Command,
    },
    /// Maintainer commands on the local store of a clone (no network)
    Maint(maint::Maint),
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Repo { command } => repo::run(command, environment),
        Command::Maint(arguments) => maint::run(arguments),
    }
}

pub fn schema() -> Result<Value, AgentError> {
    let mut commands = json!({
        "repo verify": output_schema::<VerifyReport>(),
        "repo list": output_schema::<repo_list::RepoList>(),
        "repo add": output_schema::<repo_add::AddReport>(),
        "repo new": output_schema::<repo_new::NewReport>(),
        "repo copy": output_schema::<repo_copy::CopyReport>(),
        "repo remove": output_schema::<repo_remove::RemoveReport>(),
        "repo sync": output_schema::<repo_sync::SyncReport>(),
        "repos.toml": schema_for!(ReposFile),
    });
    if let (Some(all), Value::Object(maint)) = (commands.as_object_mut(), maint::schema()) {
        all.extend(maint);
    }
    Ok(json!({ "commands": commands }))
}
