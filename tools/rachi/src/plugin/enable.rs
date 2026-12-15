//! `rachi plugin enable` and `rachi plugin disable`: the user's set of enabled plugins.
//!
//! A plugin that cannot be loaded is not enabled (`plugin.not_loadable`); one the enabled shell
//! cannot host is code 6 with the missing capability (`rachi_plugin::host::require_shell`).
//! Every real change raises the revision of the user's place; asking for the state the plugin
//! is in already changes nothing and raises nothing.

use std::collections::BTreeSet;

use rachi_agent::{AgentError, Report};
use rachi_paths::UserPaths;
use rachi_plugin::errors::{NOT_INSTALLED, NOT_LOADABLE};
use rachi_plugin::host::require_shell;
use rachi_plugin::{enabled, revision};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::inventory::{Found, inspect_all, places};
use super::revision::next_revision;
use super::service;
use super::shell::enabled_shell;
use super::user_paths;
use crate::Environment;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Enable,
    Disable,
}

/// What `rachi plugin enable` and `rachi plugin disable` print.
#[derive(Serialize, JsonSchema)]
pub struct Changed {
    /// Nothing was written: this is what would change.
    pub dry_run: bool,
    pub plugin: String,
    /// The state the plugin is in now.
    pub enabled: bool,
    /// False: it was in that state already and nothing was written.
    pub changed: bool,
    /// The revision of the user's place after the change (with `--dry-run`, the one it would
    /// reach); null when nothing changes.
    pub revision: Option<u64>,
}

pub fn enabled_ids(user: Option<&UserPaths>) -> Result<BTreeSet<String>, AgentError> {
    let Some(user) = user else {
        return Ok(BTreeSet::new());
    };
    enabled::read(&user.plugin_enabled_file()).map_err(|reason| {
        AgentError::internal(format!(
            "{}: {reason}",
            user.plugin_enabled_file().display()
        ))
    })
}

fn not_installed(plugin: &str) -> AgentError {
    AgentError::new(NOT_INSTALLED, format!("no plugin `{plugin}` is installed"))
        .detail("plugin", plugin)
}

fn refuse_unloadable(found: &Found) -> AgentError {
    AgentError::new(
        NOT_LOADABLE,
        format!(
            "{} cannot be loaded ({}): see `rachi plugin validate --installed`",
            found.entry.id,
            found.entry.findings.join(", ")
        ),
    )
    .detail("plugin", found.entry.id.as_str())
    .detail("findings", found.entry.findings.clone())
}

pub fn run(
    change: Change,
    plugin: &str,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let user = user_paths(environment).ok_or_else(|| {
        AgentError::internal("no home directory to keep the list of enabled plugins in")
    })?;
    let mut host = environment.reader();
    let shell = enabled_shell(&mut host, &environment.system, Some(&user))?;
    let mut set = enabled_ids(Some(&user))?;
    let places = places(Some(&user), &environment.system);
    let found = inspect_all(&places, shell.as_ref(), &set)
        .into_iter()
        .find(|found| found.entry.id == plugin);
    let want = change == Change::Enable;
    let mut has_service = !want;
    if want {
        let found = found.as_ref().ok_or_else(|| not_installed(plugin))?;
        let Some(installed) = &found.plugin else {
            return Err(refuse_unloadable(found));
        };
        let host_caps = shell
            .as_ref()
            .map(|shell| (shell.address.as_str(), &shell.caps));
        require_shell(&installed.manifest, host_caps)?;
        has_service = service::has_runnable_service(installed)?;
    } else if found.is_none() && !set.contains(plugin) {
        return Err(not_installed(plugin));
    } else if let Some(installed) = found.as_ref().and_then(|found| found.plugin.as_ref()) {
        has_service = !installed.manifest.services.is_empty();
    }
    let changed = if want {
        set.insert(plugin.to_owned())
    } else {
        set.remove(plugin)
    };
    let running = changed && !dry_run && has_service;
    if running && want {
        service::start(host.as_mut(), plugin)?;
    }
    let revision = if changed {
        let recorded = record(&user, &set, dry_run);
        if recorded.is_err() && running && want {
            let _ = service::stop(host.as_mut(), plugin);
        }
        Some(recorded?)
    } else {
        None
    };
    if running && !want {
        let stopped = service::stop(host.as_mut(), plugin);
        if found.as_ref().is_some_and(|found| found.plugin.is_some()) {
            stopped?;
        }
    }
    let verb = if want { "enabled" } else { "disabled" };
    let text = if changed {
        format!("{plugin} {verb}")
    } else {
        format!("{plugin} was {verb} already")
    };
    let data = serde_json::to_value(Changed {
        dry_run,
        plugin: plugin.to_owned(),
        enabled: want,
        changed,
        revision,
    })
    .map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

fn record(user: &UserPaths, set: &BTreeSet<String>, dry_run: bool) -> Result<u64, AgentError> {
    if dry_run {
        return next_revision(&user.plugin_revision_file());
    }
    enabled::write(&user.plugin_enabled_file(), set).map_err(AgentError::internal)?;
    let raised = revision::bump(&user.plugin_revision_file()).map_err(AgentError::internal)?;
    Ok(raised.revision)
}
