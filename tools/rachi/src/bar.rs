//! `rachi bar *` (spec 05.10): the commands that shape the bar.
//!
//! Only the answer without a bar is here. With no implementation of the kind `shell` enabled
//! (the empty state, ADR-0042 p. 6), or with one that lacks `shell.bar`, every command is
//! `module.unsupported` (code 6); `details.module` is the address of that implementation, or
//! null when there is none. The bar itself is written with the shell.

use clap::{Subcommand, ValueEnum};
use rachi_agent::{AgentError, Report, ids, output_schema};
use rachi_caps::{CapSet, shell};
use rachi_module::manifest::Kind;
use rachi_module::registry::Installed;
use rachi_plugin::host::find_cap;
use serde_json::{Value, json};

use crate::Environment;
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

#[derive(Subcommand)]
pub enum ModuleCommand {
    /// List the modules of the bar by lane
    List,
    /// Put a module into a lane
    Add {
        id: String,
        #[arg(long, value_enum)]
        lane: Lane,
        #[arg(long)]
        index: Option<u32>,
    },
    /// Take a module off the bar
    Remove { id: String },
    /// Move a module to another place
    Move {
        id: String,
        #[arg(long, value_enum)]
        lane: Lane,
        #[arg(long)]
        index: u32,
    },
}

#[derive(Subcommand)]
pub enum Command {
    /// Change the archetype of the bar
    Preset { id: String },
    /// Put the bar on a side of the screen
    Position {
        #[arg(value_enum)]
        position: Position,
    },
    /// Arrange the modules of the bar
    Module {
        #[command(subcommand)]
        command: ModuleCommand,
    },
    /// Read a setting of the bar
    Get { key: String },
    /// Change a setting of the bar
    Set { key: String, value: String },
    /// Drop the user's layer of the bar, whole or for one monitor
    Reset {
        #[arg(long)]
        monitor: Option<String>,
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

/// Every `rachi bar` command: nothing yet answers but the refusal.
pub fn run(_command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let modules = load(environment)?;
    let enabled = modules
        .registry
        .enabled_of_kind(&modules.enabled, Kind::Shell);
    let Some(installed) = enabled else {
        return Err(unsupported("no shell is enabled", None));
    };
    let address = installed.manifest.address();
    if caps_of(installed).has(shell::BAR) {
        return Err(
            AgentError::new(ids::MODULE_DEFERRED, "the bar commands are not written yet")
                .detail("module", address),
        );
    }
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

/// The schema of `bar.toml` (the user's layer) and of what the shell draws from it.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "file": output_schema::<rachi_config::Bar>(),
        "resolved": output_schema::<rachi_config::Resolved>(),
    }))
}
