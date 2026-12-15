//! The service of a plugin (05.3): starting and stopping its user unit, and `rachi plugin
//! run-service`, the `ExecStart` of the template `rachi-plugin@.service`.
//!
//! The unit runs no path from a manifest. `run-service` finds the plugin by its receipt, wants it
//! enabled, asks `rachi_plugin::service::resolve` for the one program under the plugin's own
//! `service/` directory and replaces itself with it, so the process in the unit's control group is
//! the plugin's own.

use std::os::unix::process::CommandExt;
use std::process::Command;

use rachi_agent::AgentError;
use rachi_host::Host;
use rachi_plugin::errors::{SERVICE_FAILED, SERVICE_REFUSED};
use rachi_plugin::installed::InstalledPlugin;
use rachi_plugin::service::{resolve, unit_of};

use super::enable::enabled_ids;
use super::inventory::{inspect_all, places};
use super::user_paths;
use crate::Environment;

pub fn refused(plugin: &str, reason: impl std::fmt::Display) -> AgentError {
    AgentError::new(
        SERVICE_REFUSED,
        format!("the service of {plugin} cannot run: {reason}"),
    )
    .detail("plugin", plugin)
    .detail("reason", reason.to_string())
}

/// Whether the plugin has a service, after checking that its program may run; the refusal is
/// `plugin.service_refused`.
pub fn has_runnable_service(plugin: &InstalledPlugin) -> Result<bool, AgentError> {
    resolve(plugin)
        .map(|program| program.is_some())
        .map_err(|reason| refused(&plugin.id, reason))
}

/// `systemctl --user enable --now rachi-plugin@<id>.service`: starts it now and with the session.
pub fn start(host: &mut dyn Host, plugin: &str) -> Result<(), AgentError> {
    ask(host, plugin, "enable")
}

/// `systemctl --user disable --now rachi-plugin@<id>.service`.
pub fn stop(host: &mut dyn Host, plugin: &str) -> Result<(), AgentError> {
    ask(host, plugin, "disable")
}

fn ask(host: &mut dyn Host, plugin: &str, verb: &str) -> Result<(), AgentError> {
    let unit = unit_of(plugin);
    let argv = ["systemctl", "--user", verb, "--now", unit.as_str()];
    let failed = |reason: String| {
        AgentError::new(
            SERVICE_FAILED,
            format!("{unit}: {verb} --now failed: {reason}"),
        )
        .detail("plugin", plugin)
        .detail("unit", unit.as_str())
        .detail("reason", reason)
    };
    let output = host
        .run(&argv, None)
        .map_err(|cause| failed(cause.to_string()))?;
    if output.success() {
        return Ok(());
    }
    Err(failed(
        String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    ))
}

/// Runs the program of plugin `id`; returns only with the error, because on success the process is
/// the program.
pub fn run_service(
    id: &str,
    environment: &Environment,
) -> Result<std::convert::Infallible, AgentError> {
    let user = user_paths(environment);
    let enabled = enabled_ids(user.as_ref())?;
    if !enabled.contains(id) {
        return Err(refused(id, "the plugin is not enabled"));
    }
    let places = places(user.as_ref(), &environment.system);
    let installed = inspect_all(&places, None, &enabled)
        .into_iter()
        .find(|found| found.entry.id == id)
        .and_then(|found| found.plugin)
        .ok_or_else(|| refused(id, "no installed plugin the receipt vouches for"))?;
    let program = resolve(&installed)
        .map_err(|reason| refused(id, reason))?
        .ok_or_else(|| refused(id, "the manifest has no service"))?;
    let cause = Command::new(&program)
        .current_dir(&installed.directory)
        .exec();
    Err(refused(
        id,
        format!("{} did not start: {cause}", program.display()),
    ))
}
