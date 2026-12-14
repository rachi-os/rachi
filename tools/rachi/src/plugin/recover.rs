//! `rachi plugin recover`: settles an install, update, rollback or uninstall that was interrupted
//! and left its journal (`rachi_plugin::change::recover`, the direction rules are in its docs).

use rachi_agent::{AgentError, Report};
use rachi_plugin::change::{self, Recovery};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::transaction::{layout_of, user};
use crate::Environment;

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Settled {
    /// No journal of this plugin.
    Nothing,
    /// The change was taken back; the plugin is as before it.
    Undone,
    /// The change was completed.
    Finished,
}

/// What `recover` prints.
#[derive(Serialize, JsonSchema)]
pub struct Recovered {
    /// Nothing was written: this is what would be done.
    pub dry_run: bool,
    pub plugin: String,
    pub settled: Settled,
}

pub fn run(
    plugin: &str,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let layout = layout_of(&user(environment)?);
    let recovery = if dry_run {
        change::recovery_of(&layout, plugin)
    } else {
        change::recover(&layout, plugin)
    }
    .map_err(AgentError::internal)?;
    let (settled, text) = match recovery {
        Recovery::Nothing => (Settled::Nothing, format!("{plugin} has nothing to recover")),
        Recovery::Undone => (
            Settled::Undone,
            format!("{plugin}: the interrupted change is taken back"),
        ),
        Recovery::Finished => (
            Settled::Finished,
            format!("{plugin}: the interrupted change is completed"),
        ),
    };
    let data = serde_json::to_value(Recovered {
        dry_run,
        plugin: plugin.to_owned(),
        settled,
    })
    .map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}
