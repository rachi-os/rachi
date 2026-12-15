//! `rachi plugin` (05.3): `list`, `validate`, `install`, `update`, `rollback`, `uninstall`, `new`,
//! `enable`, `disable` (which start and stop the plugin's service unit), `run-service`.
//!
//! The enabled set is one file of the user (`UserPaths::plugin_enabled_file`) for plugins of both
//! scopes; changing it raises the revision of the user's place (`revision.json`) so that the
//! shell rereads the set.

mod bump;
mod doctor;
mod enable;
mod install;
mod inventory;
mod list;
mod loads;
mod new;
mod recover;
mod remove;
mod revision;
mod service;
mod shell;
mod transaction;
mod validate;

use std::path::PathBuf;

use clap::{ArgGroup, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_paths::UserPaths;
use rachi_plugin::change::Downgrade;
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
    /// Install a plugin from a package of our repository; nothing is enabled
    Install {
        /// The plugin directory under the packages directory of our repository
        source: PathBuf,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Replace an installed plugin by the version in a package of our repository; the old files
    /// are kept for `rollback` until the next update
    Update {
        /// The plugin directory under the packages directory of our repository
        source: PathBuf,
        /// Take a version older than the installed one (refused by default)
        #[arg(long)]
        allow_downgrade: bool,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Put back the version the last update replaced (a second rollback goes forward again)
    Rollback {
        /// The plugin id
        plugin: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Remove an installed plugin, by its receipt, and the version kept for a rollback
    Uninstall {
        /// The plugin id
        plugin: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Settle an interrupted install, update, rollback or uninstall by its journal: taken back
    /// before the revision was raised, completed after
    Recover {
        /// The plugin id
        plugin: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// The revision counter of a place
    Revision {
        #[command(subcommand)]
        command: RevisionCommand,
    },
    /// What the shell host loads: makes a new generation `g<N>` when a revision moved and prints the
    /// QML files of the enabled plugins in it, with the files to watch; run by the shell, not by hand
    Loads {
        /// Remove this old generation, now that the shell no longer uses it (repeatable)
        #[arg(long, value_name = "N")]
        release: Vec<u64>,
    },
    /// Write a new plugin that passes `validate`: manifest, service, UI file, README, LICENSE, AGENTS.md
    New {
        /// The plugin id
        plugin: String,
        /// Where to write it (default: a directory named by the id, here); must be empty or absent
        #[arg(long)]
        dir: Option<PathBuf>,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Enable an installed plugin; refused when the enabled shell cannot host it
    Enable {
        /// The plugin id
        plugin: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Run the service of an enabled plugin; the `ExecStart` of `rachi-plugin@.service`, not for hand use
    #[command(hide = true)]
    RunService {
        /// The plugin id (the instance name of the unit)
        plugin: String,
    },
    /// Disable a plugin; its files stay
    Disable {
        /// The plugin id
        plugin: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
}

#[derive(Subcommand)]
pub enum RevisionCommand {
    /// Refresh the receipts of the system plugins the package manager laid down and raise the
    /// system revision, once per transaction; run by the pacman hook, as root
    Bump {
        /// The system place (`/var/lib/rachi/plugins`)
        #[arg(long, required = true)]
        system: bool,
        /// The id of the package transaction; the same id twice does nothing the second time
        #[arg(long)]
        transaction: Option<String>,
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
        Command::Install { source, dry_run } => install::run(
            install::Put::Install,
            source,
            Downgrade::Refuse,
            dry_run.dry_run,
            environment,
        ),
        Command::Update {
            source,
            allow_downgrade,
            dry_run,
        } => install::run(
            install::Put::Update,
            source,
            if *allow_downgrade {
                Downgrade::Allow
            } else {
                Downgrade::Refuse
            },
            dry_run.dry_run,
            environment,
        ),
        Command::Revision {
            command:
                RevisionCommand::Bump {
                    transaction,
                    dry_run,
                    ..
                },
        } => bump::run(transaction.as_deref(), dry_run.dry_run, environment),
        Command::Loads { release } => loads::run(release, environment),
        Command::Recover { plugin, dry_run } => recover::run(plugin, dry_run.dry_run, environment),
        Command::Rollback { plugin, dry_run } => {
            remove::run(remove::Take::Rollback, plugin, dry_run.dry_run, environment)
        }
        Command::Uninstall { plugin, dry_run } => remove::run(
            remove::Take::Uninstall,
            plugin,
            dry_run.dry_run,
            environment,
        ),
        Command::New {
            plugin,
            dir,
            dry_run,
        } => new::run(plugin, dir.as_deref(), dry_run.dry_run),
        Command::RunService { plugin } => {
            service::run_service(plugin, environment).map(|never| match never {})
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
            "install": output_schema::<transaction::Transaction>(),
            "update": output_schema::<transaction::Transaction>(),
            "rollback": output_schema::<transaction::Transaction>(),
            "uninstall": output_schema::<transaction::Transaction>(),
            "revision bump": output_schema::<bump::Bump>(),
            "loads": output_schema::<loads::Loads>(),
            "recover": output_schema::<recover::Recovered>(),
            "new": output_schema::<new::Scaffolded>(),
            "enable": output_schema::<enable::Changed>(),
            "disable": output_schema::<enable::Changed>(),
        },
        "doctor": doctor::finding_ids(),
    }))
}
