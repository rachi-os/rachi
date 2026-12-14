//! `rachi plugin rollback` and `rachi plugin uninstall`. An uninstall also takes the plugin out of
//! the user's enabled set, once the files are gone.

use rachi_agent::{AgentError, Report};
use rachi_plugin::change;
use rachi_plugin::install::InstallError;
use serde_json::Value;

use super::enable::enabled_ids;
use super::transaction::{Action, layout_of, report, user};
use crate::Environment;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Take {
    Rollback,
    Uninstall,
}

pub fn run(
    take: Take,
    plugin: &str,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let user = user(environment)?;
    let layout = layout_of(&user);
    let changed = match (take, dry_run) {
        (Take::Rollback, true) => change::check_rollback(plugin, &layout),
        (Take::Rollback, false) => change::rollback(plugin, &layout),
        (Take::Uninstall, true) => change::check_uninstall(plugin, &layout),
        (Take::Uninstall, false) => change::uninstall(plugin, &layout),
    }
    .map_err(InstallError::into_agent_error)?;
    if take == Take::Uninstall && !dry_run {
        forget(&user, plugin)?;
    }
    let action = match take {
        Take::Rollback => Action::Rollback,
        Take::Uninstall => Action::Uninstall,
    };
    report(action, changed, dry_run, &user)
}

fn forget(user: &rachi_paths::UserPaths, plugin: &str) -> Result<(), AgentError> {
    let mut set = enabled_ids(Some(user))?;
    if set.remove(plugin) {
        rachi_plugin::enabled::write(&user.plugin_enabled_file(), &set)
            .map_err(AgentError::internal)?;
    }
    Ok(())
}
