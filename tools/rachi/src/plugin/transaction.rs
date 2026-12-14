//! What `install`, `update`, `rollback` and `uninstall` print, and the place they write to.

use rachi_agent::{AgentError, Report};
use rachi_paths::UserPaths;
use rachi_plugin::change::Changed;
use rachi_plugin::install::Layout;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::revision::{current_revision, next_revision};
use super::user_paths;
use crate::Environment;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Install,
    Update,
    Rollback,
    Uninstall,
}

impl Action {
    fn past(self) -> &'static str {
        match self {
            Self::Install => "installed",
            Self::Update => "updated",
            Self::Rollback => "rolled back",
            Self::Uninstall => "uninstalled",
        }
    }
}

/// What the four commands print.
#[derive(Serialize, JsonSchema)]
pub struct Transaction {
    /// Nothing was written: this is what would change.
    pub dry_run: bool,
    pub action: Action,
    pub plugin: String,
    /// The version in place afterwards; null after `uninstall`.
    pub version: Option<String>,
    /// The version that was replaced, rolled away from or removed; null for `install`.
    pub replaced: Option<String>,
    /// False: the plugin was in the asked state already and nothing was written.
    pub changed: bool,
    /// The revision of the user's place after the change (with `--dry-run`, the one it would
    /// reach); null when nothing changes.
    pub revision: Option<u64>,
}

pub fn user(environment: &Environment) -> Result<UserPaths, AgentError> {
    user_paths(environment)
        .ok_or_else(|| AgentError::internal("no home directory to install plugins in"))
}

pub fn layout_of(user: &UserPaths) -> Layout {
    Layout {
        plugins_dir: user.plugins_dir(),
        receipts_dir: user.plugin_receipts_dir(),
        revision_file: user.plugin_revision_file(),
    }
}

pub fn report(
    action: Action,
    changed: Changed,
    dry_run: bool,
    user: &UserPaths,
) -> Result<Report<Value>, AgentError> {
    let revision = match (changed.changed, dry_run) {
        (false, _) => None,
        (true, true) => Some(next_revision(&user.plugin_revision_file())?),
        (true, false) => Some(current_revision(&user.plugin_revision_file())?),
    };
    let text = if !changed.changed {
        format!("{} is at that version already", changed.id)
    } else if dry_run {
        format!("would have {} {}", action.past(), changed.id)
    } else {
        format!("{} {}", changed.id, action.past())
    };
    let data = serde_json::to_value(Transaction {
        dry_run,
        action,
        plugin: changed.id,
        version: changed.version,
        replaced: changed.replaced,
        changed: changed.changed,
        revision,
    })
    .map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}
