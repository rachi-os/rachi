//! `rachi notify list|clear|dnd|dismiss|send`: what `rachi-notifyd` holds, asked over its socket (05.1).
//!
//! The daemon is the one that knows; every command needs it running. `clear`, `dnd` and `dismiss`
//! change it, so they take `--dry-run`: they read the state and say what they would do.

use clap::{ArgGroup, Subcommand, ValueEnum};
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Environment;
use crate::daemon::Connection;

pub mod errors;
mod send;

const PROGRAM: &str = "rachi-notifyd";
const SERVICE: &str = "notify";

#[derive(Clone, Copy, ValueEnum)]
pub enum Switch {
    On,
    Off,
    /// The other one than now: for a key binding.
    Toggle,
}

#[derive(Subcommand)]
pub enum Command {
    /// The notifications on screen and the recent ones that were closed
    List,
    /// Forget the closed notifications; the ones on screen stay
    Clear {
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Show or switch do-not-disturb
    Dnd {
        /// `on`, `off` or `toggle`; without it only shows
        #[arg(value_enum)]
        switch: Option<Switch>,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Close notifications on screen, as the close button does: one by id, the newest, or all
    #[command(group(ArgGroup::new("target").required(true).args(["id", "last", "all"])))]
    Dismiss {
        /// The id `rachi notify list` gives
        id: Option<u32>,
        /// The newest notification on screen (the one shown last)
        #[arg(long)]
        last: bool,
        /// Every notification on screen; the history stays
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Send a notification to the session's notification server, as any program does
    Send(send::Arguments),
}

/// What `notify.state` answers, as far as the commands read it.
#[derive(Deserialize)]
struct DaemonState {
    dnd: bool,
    active: Vec<DaemonNotification>,
    history_count: usize,
    recent: Vec<DaemonClosed>,
}

#[derive(Deserialize)]
struct DaemonNotification {
    id: u32,
    app: String,
    summary: String,
    body: String,
    urgency: String,
    held: bool,
    shown_at: u64,
}

#[derive(Deserialize)]
struct DaemonClosed {
    notification: DaemonNotification,
    reason: String,
    at: u64,
}

#[derive(Deserialize)]
struct DndAnswer {
    changed: bool,
}

#[derive(Deserialize)]
struct DismissAnswer {
    dismissed: bool,
}

#[derive(Deserialize)]
struct ClearAnswer {
    removed: usize,
}

#[derive(Serialize, JsonSchema)]
struct Active {
    id: u32,
    app: String,
    summary: String,
    body: String,
    /// `low`, `normal` or `critical`.
    urgency: String,
    /// Do-not-disturb holds it: listed, but it made no toast.
    held: bool,
}

#[derive(Serialize, JsonSchema)]
struct Recent {
    id: u32,
    app: String,
    summary: String,
    /// `expired`, `dismissed`, `closed_by_call` or `undefined`.
    reason: String,
    /// When it closed, milliseconds since the Unix epoch.
    at: u64,
}

/// What `rachi notify list` prints.
#[derive(Serialize, JsonSchema)]
struct Listing {
    dnd: bool,
    active: Vec<Active>,
    /// How many entries the history holds, the ones on screen included.
    history_count: usize,
    /// The newest closed ones the daemon sends, oldest first.
    recent: Vec<Recent>,
}

/// What `rachi notify clear` prints.
#[derive(Serialize, JsonSchema)]
struct Cleared {
    /// How many closed entries went (would go, under `--dry-run`).
    removed: usize,
    dry_run: bool,
}

/// What `rachi notify dismiss` prints.
#[derive(Serialize, JsonSchema)]
struct Dismissed {
    /// The id asked for, or the newest one with `--last`; null when `--last` found nothing on screen.
    id: Option<u32>,
    /// False when it was not on screen (already closed, or no such id).
    dismissed: bool,
    dry_run: bool,
}

/// What `rachi notify dismiss --all` prints.
#[derive(Serialize, JsonSchema)]
struct DismissedAll {
    /// The ids closed (that would be, under `--dry-run`), in the order the daemon lists them.
    dismissed: Vec<u32>,
    dry_run: bool,
}

/// What `rachi notify dnd` prints.
#[derive(Serialize, JsonSchema)]
struct Dnd {
    dnd: bool,
    changed: bool,
    dry_run: bool,
}

fn printed(data: &impl Serialize) -> Result<Value, AgentError> {
    serde_json::to_value(data).map_err(AgentError::internal)
}

fn reach(environment: &Environment) -> Result<Connection, AgentError> {
    Connection::reach(environment, SERVICE, PROGRAM)
}

fn read(daemon: &mut Connection) -> Result<DaemonState, AgentError> {
    daemon.ask("notify.state", json!({}))
}

fn list(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let state = read(&mut reach(environment)?)?;
    let text = if state.active.is_empty() {
        "no notifications on screen".to_owned()
    } else {
        state
            .active
            .iter()
            .map(|entry| format!("{} {}: {}", entry.id, entry.app, entry.summary))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let listing = Listing {
        dnd: state.dnd,
        active: state.active.into_iter().map(Active::from).collect(),
        history_count: state.history_count,
        recent: state.recent.into_iter().map(Recent::from).collect(),
    };
    Ok(Report::ok(printed(&listing)?, text))
}

fn clear(dry_run: bool, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let mut daemon = reach(environment)?;
    let removed = if dry_run {
        let state = read(&mut daemon)?;
        state.history_count.saturating_sub(state.active.len())
    } else {
        daemon
            .ask::<ClearAnswer>("notify.clear", json!({}))?
            .removed
    };
    let text = match (removed, dry_run) {
        (0, _) => "no closed notifications to forget".to_owned(),
        (count, true) => format!("would forget {count} closed notification(s)"),
        (count, false) => format!("forgot {count} closed notification(s)"),
    };
    Ok(Report::ok(printed(&Cleared { removed, dry_run })?, text))
}

fn dnd(
    switch: Option<Switch>,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let mut daemon = reach(environment)?;
    let current = read(&mut daemon)?.dnd;
    let found = match switch {
        None => Dnd {
            dnd: current,
            changed: false,
            dry_run,
        },
        Some(switch) => {
            let on = match switch {
                Switch::On => true,
                Switch::Off => false,
                Switch::Toggle => !current,
            };
            let changed = if dry_run {
                current != on
            } else {
                daemon
                    .ask::<DndAnswer>("notify.set_dnd", json!({"on": on}))?
                    .changed
            };
            Dnd {
                dnd: on,
                changed,
                dry_run,
            }
        }
    };
    let state = if found.dnd { "on" } else { "off" };
    let text = match (switch, found.changed, dry_run) {
        (None, ..) => format!("do-not-disturb is {state}"),
        (Some(_), false, _) => format!("do-not-disturb is {state} already"),
        (Some(_), true, true) => format!("would switch do-not-disturb {state}"),
        (Some(_), true, false) => format!("do-not-disturb is {state}"),
    };
    Ok(Report::ok(printed(&found)?, text))
}

fn dismiss(id: u32, dry_run: bool, daemon: &mut Connection) -> Result<Report<Value>, AgentError> {
    let dismissed = if dry_run {
        read(daemon)?.active.iter().any(|entry| entry.id == id)
    } else {
        daemon
            .ask::<DismissAnswer>("notify.dismiss", json!({"id": id}))?
            .dismissed
    };
    let text = match (dismissed, dry_run) {
        (false, _) => format!("notification {id} is not on screen"),
        (true, true) => format!("would close notification {id}"),
        (true, false) => format!("closed notification {id}"),
    };
    Ok(Report::ok(
        printed(&Dismissed {
            id: Some(id),
            dismissed,
            dry_run,
        })?,
        text,
    ))
}

/// The one shown last; of two shown together, the later id.
fn newest(state: &DaemonState) -> Option<u32> {
    state
        .active
        .iter()
        .max_by_key(|entry| (entry.shown_at, entry.id))
        .map(|entry| entry.id)
}

fn dismiss_last(dry_run: bool, daemon: &mut Connection) -> Result<Report<Value>, AgentError> {
    match newest(&read(daemon)?) {
        Some(id) => dismiss(id, dry_run, daemon),
        None => Ok(Report::ok(
            printed(&Dismissed {
                id: None,
                dismissed: false,
                dry_run,
            })?,
            "no notifications on screen".to_owned(),
        )),
    }
}

fn dismiss_all(dry_run: bool, daemon: &mut Connection) -> Result<Report<Value>, AgentError> {
    let ids: Vec<u32> = read(daemon)?.active.iter().map(|entry| entry.id).collect();
    let mut dismissed = Vec::new();
    for id in ids {
        let closed = dry_run
            || daemon
                .ask::<DismissAnswer>("notify.dismiss", json!({"id": id}))?
                .dismissed;
        if closed {
            dismissed.push(id);
        }
    }
    let text = match (dismissed.len(), dry_run) {
        (0, _) => "no notifications on screen".to_owned(),
        (count, true) => format!("would close {count} notification(s)"),
        (count, false) => format!("closed {count} notification(s)"),
    };
    Ok(Report::ok(
        printed(&DismissedAll { dismissed, dry_run })?,
        text,
    ))
}

fn dismiss_target(
    id: Option<u32>,
    all: bool,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let mut daemon = reach(environment)?;
    match (id, all) {
        (Some(id), _) => dismiss(id, dry_run, &mut daemon),
        (None, true) => dismiss_all(dry_run, &mut daemon),
        (None, false) => dismiss_last(dry_run, &mut daemon),
    }
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::List => list(environment),
        Command::Clear { dry_run } => clear(dry_run.dry_run, environment),
        Command::Dnd { switch, dry_run } => dnd(*switch, dry_run.dry_run, environment),
        Command::Dismiss {
            id, all, dry_run, ..
        } => dismiss_target(*id, *all, dry_run.dry_run, environment),
        Command::Send(arguments) => send::run(arguments, environment),
    }
}

/// What each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "list": output_schema::<Listing>(),
            "clear": output_schema::<Cleared>(),
            "dnd": output_schema::<Dnd>(),
            "dismiss": output_schema::<Dismissed>(),
            "dismiss_all": output_schema::<DismissedAll>(),
            "send": send::schema(),
        },
    }))
}

impl From<DaemonNotification> for Active {
    fn from(entry: DaemonNotification) -> Self {
        Self {
            id: entry.id,
            app: entry.app,
            summary: entry.summary,
            body: entry.body,
            urgency: entry.urgency,
            held: entry.held,
        }
    }
}

impl From<DaemonClosed> for Recent {
    fn from(entry: DaemonClosed) -> Self {
        Self {
            id: entry.notification.id,
            app: entry.notification.app,
            summary: entry.notification.summary,
            reason: entry.reason,
            at: entry.at,
        }
    }
}
