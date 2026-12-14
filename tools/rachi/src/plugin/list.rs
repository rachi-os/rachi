//! `rachi plugin list`.

use rachi_agent::{AgentError, Report};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::inventory::{Entry, Status, inspect_all, places};
use super::shell::enabled_shell;
use super::user_paths;
use crate::Environment;

/// What `rachi plugin list` prints.
#[derive(Serialize, JsonSchema)]
pub struct Listing {
    /// The enabled shell the plugins are held against, or null (no shell enabled).
    pub shell: Option<String>,
    pub plugins: Vec<Entry>,
}

fn label(status: Status) -> &'static str {
    match status {
        Status::Ready => "ready",
        Status::Incompatible => "incompatible with the enabled shell",
        Status::Modified => "modified since the install",
        Status::Unknown => "unknown directory",
    }
}

fn line(entry: &Entry) -> String {
    let version = entry.version.as_deref().unwrap_or("-");
    let enabled = if entry.enabled { "enabled" } else { "disabled" };
    let mut text = format!(
        "{}  {version}  {enabled}  {}",
        entry.id,
        label(entry.status)
    );
    if !entry.missing.is_empty() {
        text.push_str(&format!(" (lacks {})", entry.missing.join(", ")));
    }
    if !entry.findings.is_empty() {
        text.push_str(&format!(" ({})", entry.findings.join(", ")));
    }
    text
}

pub fn run(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user = user_paths(environment);
    let mut host = environment.reader();
    let shell = enabled_shell(&mut host, &environment.system, user.as_ref())?;
    let enabled = super::enable::enabled_ids(user.as_ref()).unwrap_or_default();
    let places = places(user.as_ref(), &environment.system);
    let plugins: Vec<Entry> = inspect_all(&places, shell.as_ref(), &enabled)
        .into_iter()
        .map(|found| found.entry)
        .collect();
    let text = if plugins.is_empty() {
        "no plugins installed".to_owned()
    } else {
        plugins.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    let listing = Listing {
        shell: shell.map(|shell| shell.address),
        plugins,
    };
    let data = serde_json::to_value(&listing).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}
