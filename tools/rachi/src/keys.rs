//! `rachi keys list|set|unset|reset|conflicts`: the binds of `wm.toml` by chord (ADR-0058, ADR-0068).
//!
//! A change writes only the user's `wm.toml` (`rachi-config`), then makes the compositor's files as
//! `rachi wm generate` does. When that fails the user's file is put back as it was, byte for byte,
//! and the error is returned: the transaction of ADR-0058.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;

use clap::Subcommand;
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_config::{Action, Applied, Arg, Bind, Chord, Config, Takes, Wm};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Environment;
use crate::config::configuration;
use crate::plugin::user_paths;
use crate::wm::generate::{Generation, produce};
use crate::wm::{default_wm, printed};

#[derive(Subcommand)]
pub enum Command {
    /// List every bind: the defaults under the user's own
    List,
    /// Bind a chord to an action or to a program, in place of what it was
    Set {
        /// The chord, `Super+Shift+F5`; any order of the modifiers
        chord: String,
        /// The action to run, `window.close`; or give a program after `--`
        #[arg(long)]
        action: Option<String>,
        /// The argument of the action: a workspace number, or a size change like `+10%`
        #[arg(long, requires = "action")]
        arg: Option<String>,
        /// A name for the bind, shown in lists
        #[arg(long)]
        title: Option<String>,
        /// Holding the chord does not repeat it
        #[arg(long)]
        no_repeat: bool,
        /// The bind works while the screen is locked
        #[arg(long)]
        locked: bool,
        /// The least time between two runs
        #[arg(long)]
        cooldown_ms: Option<u32>,
        /// The program and its arguments, after `--`
        #[arg(last = true)]
        command: Vec<String>,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Take a chord away from the defaults
    Unset {
        chord: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Drop the user's bind of a chord, or all of them
    Reset {
        /// The chord; without it every bind of the user's goes
        chord: Option<String>,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Where the user's binds cover a default or a chord the compositor keeps
    Conflicts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Layer {
    Default,
    User,
}

/// One bind as the session has it.
#[derive(Serialize, JsonSchema)]
struct Entry {
    /// The canonical chord.
    chord: String,
    /// `user` when the user's file sets it, else `default`.
    layer: Layer,
    /// The user turned a default bind off; the rest says what it was.
    off: bool,
    action: Option<Action>,
    arg: Option<Arg>,
    command: Vec<String>,
    title: Option<String>,
    repeat: bool,
    locked: bool,
    cooldown_ms: Option<u32>,
}

/// What `rachi keys list` prints.
#[derive(Serialize, JsonSchema)]
struct Listing {
    binds: Vec<Entry>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Kind {
    /// The user's bind stands where a default one was.
    ReplacesDefault,
    /// The user turned a default bind off.
    TurnsOffDefault,
    /// The chord is one the compositor keeps for itself.
    Compositor,
}

#[derive(Serialize, JsonSchema)]
struct Conflict {
    chord: String,
    kind: Kind,
    /// What the default bind did.
    default: Option<String>,
    /// What the chord does now; none when it is off.
    now: Option<String>,
}

/// What `rachi keys conflicts` prints.
#[derive(Serialize, JsonSchema)]
struct Conflicts {
    conflicts: Vec<Conflict>,
}

/// What `set`, `unset` and `reset` print.
#[derive(Serialize, JsonSchema)]
struct Written {
    #[serde(flatten)]
    applied: Applied,
    /// The compositor's files made after the write; none when nothing changed or with `--dry-run`.
    generation: Option<Generation>,
}

fn canonical(name: &str) -> String {
    Chord::parse(name).map_or_else(|_| name.to_owned(), |chord| chord.to_string())
}

fn by_chord(wm: &Wm) -> BTreeMap<String, &Bind> {
    wm.bind
        .iter()
        .map(|(name, bind)| (canonical(name), bind))
        .collect()
}

fn entries(wm: &Wm, defaults: &Wm) -> Vec<Entry> {
    let own = by_chord(defaults);
    by_chord(wm)
        .into_iter()
        .map(|(chord, bind)| {
            let default = own.get(&chord).copied();
            let layer = if default == Some(bind) {
                Layer::Default
            } else {
                Layer::User
            };
            let shown = if bind.off {
                default.unwrap_or(bind)
            } else {
                bind
            };
            Entry {
                chord,
                layer,
                off: bind.off,
                action: shown.action,
                arg: shown.arg.clone(),
                command: shown.command.clone(),
                title: shown.title.clone(),
                repeat: shown.repeat,
                locked: shown.locked,
                cooldown_ms: shown.cooldown_ms,
            }
        })
        .collect()
}

fn summary(bind: &Bind) -> String {
    match (&bind.action, &bind.arg) {
        (Some(action), Some(Arg::Number(number))) => format!("{} {number}", action.name()),
        (Some(action), Some(Arg::Text(text))) => format!("{} {text}", action.name()),
        (Some(action), None) => action.name(),
        (None, _) => bind.command.join(" "),
    }
}

/// The chords a compositor keeps for itself, whatever `wm.toml` says.
fn kept_by(compositor: &str) -> &'static [&'static str] {
    match compositor {
        "niri" => &["Alt+Tab"],
        _ => &[],
    }
}

fn conflicts(wm: &Wm, defaults: &Wm, compositor: &str) -> Vec<Conflict> {
    let own = by_chord(defaults);
    let kept = kept_by(compositor);
    let mut found = Vec::new();
    for (chord, bind) in by_chord(wm) {
        let default = own.get(&chord).copied();
        let replaces = default.filter(|default| *default != bind);
        let kind = match (replaces, bind.off, kept.contains(&chord.as_str())) {
            (Some(_), true, _) => Kind::TurnsOffDefault,
            (Some(_), false, _) => Kind::ReplacesDefault,
            (None, false, true) => Kind::Compositor,
            _ => continue,
        };
        found.push(Conflict {
            default: replaces.map(summary),
            now: (!bind.off).then(|| summary(bind)),
            chord,
            kind,
        });
    }
    found
}

fn the_wm(environment: &Environment) -> Result<Wm, AgentError> {
    configuration(environment)?.wm()
}

fn list(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let binds = entries(&the_wm(environment)?, &Wm::default());
    let text = binds
        .iter()
        .map(|entry| {
            let what = if entry.off {
                "off".to_owned()
            } else {
                entry
                    .action
                    .map_or_else(|| entry.command.join(" "), |action| action.name())
            };
            format!("{}\t{what}", entry.chord)
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Report::ok(printed(&Listing { binds })?, text))
}

fn conflicts_report(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let found = conflicts(
        &the_wm(environment)?,
        &Wm::default(),
        &default_wm(environment)?,
    );
    let text = found
        .iter()
        .map(|conflict| {
            let was = conflict
                .default
                .as_deref()
                .unwrap_or("kept by the compositor");
            let now = conflict.now.as_deref().unwrap_or("off");
            format!("{}\t{was} -> {now}", conflict.chord)
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Report::ok(printed(&Conflicts { conflicts: found })?, text))
}

fn restore(file: &std::path::Path, earlier: Option<&[u8]>) {
    let _ = match earlier {
        Some(bytes) => fs::write(file, bytes),
        None => fs::remove_file(file).or_else(|cause| match cause.kind() {
            ErrorKind::NotFound => Ok(()),
            _ => Err(cause),
        }),
    };
}

/// Applies a change to the user's `wm.toml` and makes the compositor's files; a failure of the
/// second step puts the first back.
fn write(
    environment: &Environment,
    dry_run: bool,
    change: impl FnOnce(&Config) -> Result<Applied, AgentError>,
) -> Result<Report<Value>, AgentError> {
    let config = configuration(environment)?;
    let file = user_paths(environment)
        .ok_or_else(|| AgentError::internal("the user's configuration directory is unknown"))?
        .config_file("wm");
    let earlier = fs::read(&file).ok();
    let applied = change(&config)?;
    let generation = if dry_run || applied.changes.is_empty() {
        None
    } else {
        match produce(false, false, environment) {
            Ok(generation) => Some(generation),
            Err(error) => {
                restore(&file, earlier.as_deref());
                return Err(error);
            }
        }
    };
    let verb = if dry_run { "would change" } else { "changed" };
    let mut lines: Vec<String> = applied
        .changes
        .iter()
        .map(|change| format!("{verb} {}", change.key))
        .collect();
    if lines.is_empty() {
        lines.push("nothing to change".to_owned());
    }
    let text = lines.join("\n");
    Ok(Report::ok(
        printed(&Written {
            applied,
            generation,
        })?,
        text,
    ))
}

fn refused(message: String, argument: &str) -> AgentError {
    AgentError::invalid_input(message).detail("argument", argument)
}

fn parsed_action(id: &str) -> Result<Action, AgentError> {
    serde_json::from_value(Value::String(id.to_owned()))
        .map_err(|_| refused(format!("`{id}` is not an action of the binds"), "--action"))
}

fn parsed_arg(action: Action, text: &str) -> Result<Arg, AgentError> {
    match action.takes() {
        Takes::Index => text.parse().map(Arg::Number).map_err(|_| {
            refused(
                format!("`{}` needs a workspace number, not `{text}`", action.name()),
                "--arg",
            )
        }),
        _ => Ok(Arg::Text(text.to_owned())),
    }
}

/// The flags of `set` as one bind.
struct Wanted<'flags> {
    action: Option<&'flags str>,
    arg: Option<&'flags str>,
    title: Option<&'flags str>,
    no_repeat: bool,
    locked: bool,
    cooldown_ms: Option<u32>,
    command: &'flags [String],
}

impl Wanted<'_> {
    fn bind(&self) -> Result<Bind, AgentError> {
        let action = self.action.map(parsed_action).transpose()?;
        let arg = match (action, self.arg) {
            (Some(action), Some(text)) => Some(parsed_arg(action, text)?),
            _ => None,
        };
        Ok(Bind {
            action,
            arg,
            command: self.command.to_vec(),
            title: self.title.map(str::to_owned),
            repeat: !self.no_repeat,
            locked: self.locked,
            cooldown_ms: self.cooldown_ms,
            off: false,
        })
    }
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::List => list(environment),
        Command::Conflicts => conflicts_report(environment),
        Command::Set {
            chord,
            action,
            arg,
            title,
            no_repeat,
            locked,
            cooldown_ms,
            command,
            dry_run,
        } => {
            let bind = Wanted {
                action: action.as_deref(),
                arg: arg.as_deref(),
                title: title.as_deref(),
                no_repeat: *no_repeat,
                locked: *locked,
                cooldown_ms: *cooldown_ms,
                command,
            }
            .bind()?;
            write(environment, dry_run.dry_run, |config| {
                config.set_bind(chord, &bind, dry_run.dry_run)
            })
        }
        Command::Unset { chord, dry_run } => write(environment, dry_run.dry_run, |config| {
            config.unset_bind(chord, dry_run.dry_run)
        }),
        Command::Reset { chord, dry_run } => write(environment, dry_run.dry_run, |config| {
            config.reset_bind(chord.as_deref(), dry_run.dry_run)
        }),
    }
}

/// What each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "list": output_schema::<Listing>(),
            "set": output_schema::<Written>(),
            "unset": output_schema::<Written>(),
            "reset": output_schema::<Written>(),
            "conflicts": output_schema::<Conflicts>(),
        },
    }))
}
