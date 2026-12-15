//! `rachi ui`: the effect level, the tempo and the theme transition of the shell (spec 05.5).
//!
//! Each command reads one key of `ui.toml` through `rachi-config`, or with `--set` writes it
//! to the user's layer. `effects` also says the level `auto` comes to on this machine.

mod environment;

use clap::builder::PossibleValuesParser;
use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_config::{Config, Effects, Layer};
use rachi_shell_core::{Resolved, resolve_effects};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Environment;
use crate::config::configuration;
use environment::MachineEffects;

const EFFECTS_KEY: &str = "ui.effects";
const MOTION_KEY: &str = "ui.motion";
const TEMPO_KEY: &str = "ui.tempo";
const TRANSITION_KEY: &str = "ui.theme_transition";

const EFFECTS: [&str; 4] = ["auto", "full", "reduced", "none"];
const TEMPOS: [&str; 3] = ["quick", "standard", "calm"];
const TRANSITIONS: [&str; 4] = ["crossfade", "reveal", "wipe", "instant"];

#[derive(Args)]
pub struct EffectsArguments {
    /// Set the level instead of printing it
    #[arg(long, value_name = "LEVEL", value_parser = PossibleValuesParser::new(EFFECTS))]
    set: Option<String>,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Args)]
pub struct TempoArguments {
    /// Set the tempo instead of printing it
    #[arg(long, value_name = "TEMPO", value_parser = PossibleValuesParser::new(TEMPOS))]
    set: Option<String>,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Args)]
pub struct TransitionArguments {
    /// Set the transition instead of printing it
    #[arg(long, value_name = "TRANSITION", value_parser = PossibleValuesParser::new(TRANSITIONS))]
    set: Option<String>,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Subcommand)]
pub enum Command {
    /// The effect level (auto, full, reduced, none) and what `auto` comes to here
    Effects(EffectsArguments),
    /// The pace of every animation (quick, standard, calm)
    Tempo(TempoArguments),
    /// How the shell passes from the old theme to the new (crossfade, reveal, wipe, instant)
    ThemeTransition(TransitionArguments),
}

/// What every `rachi ui` command prints.
#[derive(Serialize, JsonSchema)]
struct Setting {
    key: String,
    value: Value,
    /// `user` when the user's layer sets it, `default` otherwise.
    layer: Layer,
    /// Before a `--set`; absent when the command only reads.
    previous: Option<Value>,
    changed: bool,
    dry_run: bool,
    /// For `ui.effects`: the level in force, the reason for it.
    effective: Option<Resolved>,
}

fn read(config: &Config, key: &str) -> Result<Setting, AgentError> {
    let entry = config.get(key)?;
    Ok(Setting {
        key: entry.key,
        value: entry.value,
        layer: entry.layer,
        previous: None,
        changed: false,
        dry_run: false,
        effective: None,
    })
}

fn write(config: &Config, key: &str, value: &str, dry_run: bool) -> Result<Setting, AgentError> {
    let applied = config.set(key, value, dry_run)?;
    let mut setting = read(config, key)?;
    setting.dry_run = dry_run;
    setting.changed = !applied.changes.is_empty();
    if let Some(change) = applied.changes.into_iter().next() {
        setting.previous = Some(change.before);
        if dry_run {
            setting.value = change.after;
        }
    } else {
        setting.previous = Some(setting.value.clone());
    }
    Ok(setting)
}

fn change(
    config: &Config,
    key: &str,
    set: Option<&str>,
    dry_run: DryRunFlag,
) -> Result<Setting, AgentError> {
    match set {
        Some(value) => write(config, key, value, dry_run.dry_run),
        None => read(config, key),
    }
}

fn effective_level(setting: &Setting, environment: &Environment) -> Result<Resolved, AgentError> {
    let chosen: Effects =
        serde_json::from_value(setting.value.clone()).map_err(AgentError::internal)?;
    Ok(resolve_effects(chosen, &MachineEffects::read(environment)))
}

/// What `Theme.ui` shows besides the scheme: the effect level in force on this machine and the motion level.
pub(crate) fn live_state(environment: &Environment) -> Result<(Value, Value), AgentError> {
    let config = configuration(environment)?;
    let effects = read(&config, EFFECTS_KEY)?;
    let level = effective_level(&effects, environment)?.level;
    Ok((json!(level), read(&config, MOTION_KEY)?.value))
}

fn report(setting: Setting) -> Result<Report<Value>, AgentError> {
    let text = match (&setting.value, &setting.effective) {
        (Value::String(value), Some(effective)) => {
            format!(
                "{value} (now {})",
                json!(effective.level).as_str().unwrap_or_default()
            )
        }
        (Value::String(value), None) => value.clone(),
        (other, _) => other.to_string(),
    };
    let data = serde_json::to_value(&setting).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let config = configuration(environment)?;
    let setting = match command {
        Command::Effects(arguments) => {
            let mut setting = change(
                &config,
                EFFECTS_KEY,
                arguments.set.as_deref(),
                arguments.dry_run,
            )?;
            setting.effective = Some(effective_level(&setting, environment)?);
            setting
        }
        Command::Tempo(arguments) => change(
            &config,
            TEMPO_KEY,
            arguments.set.as_deref(),
            arguments.dry_run,
        )?,
        Command::ThemeTransition(arguments) => change(
            &config,
            TRANSITION_KEY,
            arguments.set.as_deref(),
            arguments.dry_run,
        )?,
    };
    report(setting)
}

/// The schema of what each command prints, and of `ui.toml`.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "output": output_schema::<Setting>(),
        "file": output_schema::<rachi_config::Ui>(),
    }))
}
