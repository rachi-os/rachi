//! `rachi plugin revision bump --system`: what the pacman hook of a plugin package calls once per
//! transaction (`rachi_plugin::system`, the rules are in its docs).

use rachi_agent::{AgentError, Report};
use rachi_plugin::install::Layout;
use rachi_plugin::system::{self, Bumped, SystemError};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::Environment;

/// What the command prints.
#[derive(Serialize, JsonSchema)]
pub struct Bump {
    /// Nothing was written: this is what would be done.
    pub dry_run: bool,
    pub scope: &'static str,
    pub transaction: Option<String>,
    /// This transaction was bumped already: nothing was written.
    pub skipped: bool,
    /// Plugins whose receipt was written, by id.
    pub refreshed: Vec<String>,
    /// Plugins whose receipt was removed because the package is gone.
    pub removed: Vec<String>,
    /// Plugin directories whose manifest does not read; they get no receipt.
    pub unreadable: Vec<String>,
    /// The revision of the system place afterwards (null when it has never been raised).
    pub revision: Option<u64>,
}

fn failure(cause: SystemError) -> AgentError {
    match cause {
        SystemError::BadTransaction(_) => AgentError::invalid_input(cause.to_string()),
        other => AgentError::internal(other),
    }
}

pub fn run(
    transaction: Option<&str>,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let system_paths = &environment.system;
    let layout = Layout {
        plugins_dir: system_paths.plugins_dir(),
        receipts_dir: system_paths.plugin_receipts_dir(),
        revision_file: system_paths.plugin_revision_file(),
    };
    let marker = system_paths.plugin_transaction_marker();
    let done: Bumped = if dry_run {
        system::plan(&layout, &marker, transaction)
    } else {
        system::bump(&layout, &marker, transaction)
    }
    .map_err(failure)?;
    let text = if done.skipped {
        "the system plugins are done for this transaction".to_owned()
    } else {
        format!(
            "{}system plugin receipts: {} written, {} removed",
            if dry_run { "would have: " } else { "" },
            done.refreshed.len(),
            done.removed.len()
        )
    };
    let data = serde_json::to_value(Bump {
        dry_run,
        scope: "system",
        transaction: transaction.map(str::to_owned),
        skipped: done.skipped,
        refreshed: done.refreshed,
        removed: done.removed,
        unreadable: done.unreadable,
        revision: done.revision,
    })
    .map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}
