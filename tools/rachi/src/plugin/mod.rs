//! `rachi plugin` (05.3): `list`, `validate`, `enable`, `disable`. Install, update and the rest
//! come with their own tasks.
//!
//! The enabled set is one file of the user (`UserPaths::plugin_enabled_file`) for plugins of both
//! scopes; changing it raises the revision of the user's place (`revision.json`) so that the
//! shell rereads the set.

mod doctor;
mod enable;
mod inventory;
mod list;
mod shell;
mod validate;

use std::path::PathBuf;

use clap::{ArgGroup, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_paths::UserPaths;
use serde_json::{Value, json};

use crate::Environment;
use crate::config::home_in_user_database;

pub use doctor::PluginLayer;

#[derive(Subcommand)]
pub enum Command {
    /// List the installed plugins of both scopes: version from the receipt, whether each loads
    List,
    /// Check a plugin's manifest, or with `--installed` the files of every installed plugin
    #[command(group(ArgGroup::new("target").required(true).args(["path", "installed"])))]
    Validate {
        /// A plugin directory with a `manifest.json`
        path: Option<PathBuf>,
        /// The installed files against their receipts
        #[arg(long)]
        installed: bool,
    },
    /// Enable an installed plugin; refused when the enabled shell cannot host it
    Enable {
        /// The plugin id
        plugin: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Disable a plugin; its files stay
    Disable {
        /// The plugin id
        plugin: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
}

pub(crate) fn user_paths(environment: &Environment) -> Option<UserPaths> {
    UserPaths::from_env_or_home(|| home_in_user_database(environment))
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::List => list::run(environment),
        Command::Validate { path, installed } => {
            validate::run(path.as_deref(), *installed, environment)
        }
        Command::Enable { plugin, dry_run } => {
            enable::run(enable::Change::Enable, plugin, dry_run.dry_run, environment)
        }
        Command::Disable { plugin, dry_run } => enable::run(
            enable::Change::Disable,
            plugin,
            dry_run.dry_run,
            environment,
        ),
    }
}

pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "list": output_schema::<list::Listing>(),
            "validate": output_schema::<validate::Validated>(),
            "enable": output_schema::<enable::Changed>(),
            "disable": output_schema::<enable::Changed>(),
        },
        "doctor": doctor::finding_ids(),
    }))
}
