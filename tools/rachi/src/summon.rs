//! `rachi summon <id>`: focus the window of an application, or start it (05.1).
//!
//! The decision and the desktop entry are `rachi-summon`; this module is the wiring: the windows
//! and the focus come from `rachi-wmd` over its socket, the application starts through
//! `SystemLauncher`. `--dry-run` reads the windows and says what it would do.

use std::cell::RefCell;

use clap::Args;
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_paths::UserPaths;
use rachi_summon::{Action, Desk, DesktopEntry, Started, SystemLauncher, perform, plan};
use rachi_wm::{FocusTarget, Window, WindowId};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Environment;
use crate::daemon::Connection;

const PROGRAM: &str = "rachi-wmd";
const SERVICE: &str = "wm";

#[derive(Args)]
pub struct Arguments {
    /// The desktop id of the application: `firefox` or `org.gnome.Nautilus` (`.desktop` may follow)
    id: String,
    /// Start another copy even if the application has a window
    #[arg(long)]
    new_window: bool,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

/// What `rachi summon` prints.
#[derive(Serialize, JsonSchema)]
struct Summoned {
    /// The desktop id, without `.desktop`.
    id: String,
    /// `focus`: a window of the application was (would be) focused; `start`: it was (would be) started.
    action: What,
    /// The window focused, for `focus`.
    window: Option<u64>,
    /// The argument list started, for `start`.
    argv: Option<Vec<String>>,
    /// The process id of the application, for `start`; absent under `--dry-run`.
    pid: Option<u32>,
    dry_run: bool,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum What {
    Focus,
    Start,
}

struct DaemonDesk(RefCell<Connection>);

impl Desk for DaemonDesk {
    fn windows(&self) -> Result<Vec<Window>, AgentError> {
        self.0.borrow_mut().ask("wm.windows", json!({}))
    }

    fn focus(&self, window: WindowId) -> Result<(), AgentError> {
        let target =
            serde_json::to_value(FocusTarget::Window(window)).map_err(AgentError::internal)?;
        self.0
            .borrow_mut()
            .ask::<Value>("wm.focus", target)
            .map(drop)
    }
}

fn entry_of(id: &str) -> Result<DesktopEntry, AgentError> {
    let user = UserPaths::from_env()
        .ok_or_else(|| AgentError::internal("there is no session: no HOME to look for entries"))?;
    DesktopEntry::find(&user.application_dirs(), id)
}

pub fn run(arguments: &Arguments, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let entry = entry_of(&arguments.id)?;
    let desk = DaemonDesk(RefCell::new(Connection::reach(
        environment,
        SERVICE,
        PROGRAM,
    )?));
    let action = plan(&entry, &desk.windows()?, arguments.new_window)?;
    let dry_run = arguments.dry_run.dry_run;
    let pid = if dry_run {
        None
    } else {
        match perform(&action, &desk, &SystemLauncher)? {
            Started::Process(pid) => Some(pid),
            Started::Focused(_) => None,
        }
    };
    let (what, window, argv, text) = match &action {
        Action::Focus(window) => (
            What::Focus,
            Some(window.0),
            None,
            format!(
                "{} window {}",
                if dry_run { "would focus" } else { "focused" },
                window.0
            ),
        ),
        Action::Start(launch) => (
            What::Start,
            None,
            Some(launch.argv.clone()),
            format!(
                "{} {}",
                if dry_run { "would start" } else { "started" },
                launch.argv.join(" ")
            ),
        ),
    };
    let summoned = Summoned {
        id: entry.id,
        action: what,
        window,
        argv,
        pid,
        dry_run,
    };
    Ok(Report::ok(
        serde_json::to_value(&summoned).map_err(AgentError::internal)?,
        text,
    ))
}

pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({ "commands": { "summon": output_schema::<Summoned>() } }))
}
