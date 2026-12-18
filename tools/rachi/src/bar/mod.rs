//! `rachi bar *` (spec 05.10): the commands that shape the bar.
//!
//! Every command first asks for a bar: with no implementation of the kind `shell` enabled (the
//! empty state, ADR-0042 p. 6), or with one that lacks `shell.bar`, it is `module.unsupported`
//! (code 6); `details.module` is the address of that implementation, or null when there is none.
//! With a bar the commands read and write `bar.toml`, the user's layer, through `rachi-config`:
//! settings by key, lane changes as appended edits (`edits.rs`). Each prints the bar as the shell
//! draws it, with the warnings of the settings its archetype ignores.

mod edits;
mod report;
mod settings;
mod show;

use clap::{Subcommand, ValueEnum};
use rachi_agent::{AgentError, DryRunFlag, Report, ids};
use rachi_caps::{CapSet, shell};
use rachi_module::manifest::Kind;
use rachi_module::registry::Installed;
use rachi_plugin::host::find_cap;
use serde_json::{Value, json};

use rachi_doctor::{Finding, Fix, Severity};
use rachi_paths::{SystemPaths, UserPaths};

use crate::Environment;
use crate::config::configuration;
use crate::module::load;

#[derive(Clone, Copy, ValueEnum)]
pub enum Position {
    Top,
    Bottom,
    Start,
    End,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Lane {
    Start,
    Center,
    End,
}

/// The monitor of a lane command: its own override, not the main bar.
#[derive(clap::Args)]
pub struct MonitorFlag {
    /// A connector such as `DP-1`: change (or show) the override of this monitor
    #[arg(long, value_name = "CONNECTOR")]
    monitor: Option<String>,
}

#[derive(Subcommand)]
pub enum ModuleCommand {
    /// List the modules of the bar by lane
    List {
        #[command(flatten)]
        monitor: MonitorFlag,
    },
    /// Put a module into a lane (at the end unless `--index` says where)
    Add {
        id: String,
        #[arg(long, value_enum)]
        lane: Lane,
        /// The place in the lane, counted from 0
        #[arg(long)]
        index: Option<u32>,
        #[command(flatten)]
        monitor: MonitorFlag,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Take a module off the bar
    Remove {
        id: String,
        #[command(flatten)]
        monitor: MonitorFlag,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Move a module to another place (the end of the lane unless `--index` says where)
    Move {
        id: String,
        #[arg(long, value_enum)]
        lane: Lane,
        /// The place in the lane without the module itself, counted from 0
        #[arg(long)]
        index: Option<u32>,
        #[command(flatten)]
        monitor: MonitorFlag,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
}

#[derive(Subcommand)]
pub enum Command {
    /// Change the archetype of the bar
    Preset {
        id: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Put the bar on a side of the screen
    Position {
        #[arg(value_enum)]
        position: Position,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Arrange the modules of the bar
    Module {
        #[command(subcommand)]
        command: ModuleCommand,
    },
    /// Print the bar as the shell draws it and the sockets its modules listen to
    Show,
    /// Read a setting of the bar, or the whole user's layer without a key
    Get { key: Option<String> },
    /// Change a setting of the bar
    Set {
        key: String,
        value: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Drop the user's layer of the bar: all of it, one key, or one monitor's override
    Reset {
        /// A setting of the bar; without it and without `--monitor` the whole layer goes
        #[arg(conflicts_with = "monitor")]
        key: Option<String>,
        /// A connector such as `DP-1`: drop the override of this monitor
        #[arg(long, value_name = "CONNECTOR")]
        monitor: Option<String>,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
}

/// The caps of a module as the registry declares them; a name outside it declares nothing.
pub(crate) fn caps_of(installed: &Installed) -> CapSet {
    installed
        .manifest
        .caps
        .iter()
        .filter_map(|name| find_cap(name))
        .collect()
}

/// Code 6 unless an enabled shell has the bar.
fn require_bar(environment: &Environment) -> Result<(), AgentError> {
    let modules = load(environment)?;
    let enabled = modules
        .registry
        .enabled_of_kind(&modules.enabled, Kind::Shell);
    let Some(installed) = enabled else {
        return Err(unsupported("no shell is enabled", None));
    };
    if caps_of(installed).has(shell::BAR) {
        return Ok(());
    }
    let address = installed.manifest.address();
    Err(unsupported(
        &format!("{address} has no bar"),
        Some(&address),
    ))
}

fn unsupported(reason: &str, implementation: Option<&str>) -> AgentError {
    AgentError::new(
        ids::MODULE_UNSUPPORTED,
        format!("{reason}: `rachi bar` needs {}", shell::BAR),
    )
    .detail("module", implementation)
    .detail("cap", shell::BAR.name())
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    require_bar(environment)?;
    let config = configuration(environment)?;
    match command {
        Command::Module { command } => edits::run(command, &config),
        Command::Show => show::run(&config, environment),
        other => settings::run(other, &config),
    }
}

/// The schema of `bar.toml` (the user's layer), of what the shell draws from it and of what the
/// commands print.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "file": rachi_agent::output_schema::<rachi_config::Bar>(),
        "resolved": rachi_agent::output_schema::<rachi_config::Resolved>(),
        "output": rachi_agent::output_schema::<report::BarReport>(),
        "show": rachi_agent::output_schema::<show::Shown>(),
        "doctor": finding_ids(),
    }))
}

/// The user's layer has an edit of the lanes the shell does not draw: a module the bar does not have, or
/// a place outside the module's island.
pub const EDIT_IGNORED: &str = "bar.edit_ignored";

/// The ids `rachi doctor` can raise about the bar.
pub fn finding_ids() -> Vec<&'static str> {
    vec![EDIT_IGNORED]
}

/// What `rachi doctor` says about the bar: one warning for every edit of the user's layer the shell
/// leaves out. Nothing on a system without the shell, without a home or with a layer that does not read
/// (that is `rachi config validate`'s to say). A setting the archetype ignores is no finding: it comes
/// back with the archetype.
pub fn findings(system: &SystemPaths, user: Option<&UserPaths>) -> Vec<Finding> {
    let Some(user) = user.filter(|_| system.theme_dir().is_dir()) else {
        return Vec::new();
    };
    let config = rachi_config::Config::new(user, system);
    let (Ok(bar), Ok(file)) = (config.bar(), config.bar_file()) else {
        return Vec::new();
    };
    bar.undrawn(&rachi_config::Lanes::standard())
        .into_iter()
        .map(|warning| Finding {
            id: EDIT_IGNORED,
            severity: Severity::Warning,
            evidence: format!("{}: {}", file.display(), warning.message),
            fix: Some(Fix {
                hint:
                    "The shell leaves the edit out; take it out of the file, or place the module \
                       with `rachi bar module`"
                        .to_owned(),
                command: Some("rachi bar show".to_owned()),
                auto: false,
            }),
        })
        .collect()
}
