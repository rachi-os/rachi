//! The settings of the bar by key: `preset`, `position`, `get`, `set`, `reset`.

use clap::ValueEnum;
use rachi_agent::{AgentError, Report};
use rachi_config::{Applied, Config};
use serde_json::Value;

use super::Command;
use super::report::{Outcome, report, resolved};

const FILE: &str = "bar";

/// `position` is `bar.position`; a key that already starts with `bar` is taken as it is.
fn full_key(key: &str) -> String {
    if key == FILE || key.starts_with("bar.") {
        key.to_owned()
    } else {
        format!("{FILE}.{key}")
    }
}

fn name_of<Choice: ValueEnum>(choice: Choice) -> String {
    choice
        .to_possible_value()
        .map(|value| value.get_name().to_owned())
        .unwrap_or_default()
}

/// What `reset` drops: one monitor's override, one key, or the whole layer.
fn reset_target(key: Option<&str>, monitor: Option<&str>) -> String {
    match (key, monitor) {
        (_, Some(connector)) => format!("{FILE}.monitor.{connector}"),
        (Some(key), None) => full_key(key),
        (None, None) => FILE.to_owned(),
    }
}

fn written(config: &Config, key: &str, value: &str, dry_run: bool) -> Result<Applied, AgentError> {
    config.set(&full_key(key), value, dry_run)
}

pub fn run(command: &Command, config: &Config) -> Result<Report<Value>, AgentError> {
    let (outcome, monitor) = match command {
        Command::Preset { id, dry_run } => (
            Outcome::wrote(written(config, "preset", id, dry_run.dry_run)?, None),
            None,
        ),
        Command::Position { position, dry_run } => (
            Outcome::wrote(
                written(config, "position", &name_of(*position), dry_run.dry_run)?,
                None,
            ),
            None,
        ),
        Command::Get { key } => (
            Outcome::read(
                Some(config.get(&full_key(key.as_deref().unwrap_or(FILE)))?),
                None,
            ),
            None,
        ),
        Command::Set {
            key,
            value,
            dry_run,
        } => (
            Outcome::wrote(written(config, key, value, dry_run.dry_run)?, None),
            None,
        ),
        Command::Reset {
            key,
            monitor,
            dry_run,
        } => {
            let target = reset_target(key.as_deref(), monitor.as_deref());
            let applied = config.reset(Some(&target), dry_run.dry_run)?;
            (Outcome::wrote(applied, monitor.clone()), monitor.clone())
        }
        Command::Module { .. } | Command::Show => {
            unreachable!("lane commands are run by `edits`, `show` by `show`")
        }
    };
    report(outcome, resolved(&config.bar()?, monitor.as_deref()))
}
