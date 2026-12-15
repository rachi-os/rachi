//! What every `rachi bar` command prints: the change, and the bar as the shell draws it.

use std::fmt::Write;

use rachi_agent::{AgentError, Report};
use rachi_config::{Applied, Bar, Change, Entry, Lanes, Resolved};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, JsonSchema)]
pub struct BarReport {
    /// What the command changed, or would change under `--dry-run`; empty for a read.
    pub changes: Vec<Change>,
    pub changed: bool,
    pub dry_run: bool,
    /// The monitor whose override the command works on; null for the main bar.
    pub monitor: Option<String>,
    /// For `get`: the key as the layers give it.
    pub entry: Option<Entry>,
    /// The bar as the shell draws it, with the warnings of the settings its archetype ignores.
    /// After a lane command this is the bar with the change in it, also under `--dry-run`; after
    /// `set`, `preset`, `position` and `reset` under `--dry-run` it is the bar as it is now.
    pub resolved: Resolved,
}

/// The bar of the machine for `monitor`: the base lanes under the user's layer.
pub fn resolved(bar: &Bar, monitor: Option<&str>) -> Resolved {
    bar.resolve(&Lanes::standard(), monitor)
}

pub struct Outcome {
    pub applied: Option<Applied>,
    pub entry: Option<Entry>,
    pub monitor: Option<String>,
}

impl Outcome {
    pub const fn read(entry: Option<Entry>, monitor: Option<String>) -> Self {
        Self {
            applied: None,
            entry,
            monitor,
        }
    }

    pub const fn wrote(applied: Applied, monitor: Option<String>) -> Self {
        Self {
            applied: Some(applied),
            entry: None,
            monitor,
        }
    }
}

fn lanes_text(resolved: &Resolved) -> String {
    let mut text = String::new();
    for (name, modules) in [
        ("start", &resolved.lanes.start),
        ("center", &resolved.lanes.center),
        ("end", &resolved.lanes.end),
    ] {
        let _ = writeln!(text, "{name}: {}", modules.join(", "));
    }
    text
}

pub fn report(outcome: Outcome, resolved: Resolved) -> Result<Report<Value>, AgentError> {
    let (changes, dry_run) = outcome.applied.map_or((Vec::new(), false), |applied| {
        (applied.changes, applied.dry_run)
    });
    let mut text = match &outcome.entry {
        Some(entry) => format!("{}\n", entry.value),
        None => String::new(),
    };
    for change in &changes {
        let verb = if dry_run { "would set" } else { "set" };
        let _ = writeln!(text, "{verb} {} = {}", change.key, change.after);
    }
    if outcome.entry.is_none() {
        text.push_str(&lanes_text(&resolved));
    }
    for warning in &resolved.warnings {
        let _ = writeln!(text, "warning: {}", warning.message);
    }
    let document = BarReport {
        changed: !changes.is_empty(),
        changes,
        dry_run,
        monitor: outcome.monitor,
        entry: outcome.entry,
        resolved,
    };
    let data = serde_json::to_value(&document).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text.trim_end()))
}
