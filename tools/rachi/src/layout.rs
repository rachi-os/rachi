//! `rachi layout`: the layout mode of each workspace, asked of `rachi-layoutd`.
//!
//! The daemon decides (which workspace is the active one, which modes the
//! compositor can do: it refuses the others with code 6); this side only
//! asks, and `next` walks the cycle past the modes the daemon refuses.

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, ExitCode, Report, ids, output_schema};
use rachi_ipc::client::{Client, ClientError};
use rachi_paths::UserPaths;
use rachi_wm::layout::topics::{self, GetData, SetData, WorkspaceMode};
use rachi_wm::{LayoutMode, WorkspaceId};
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::Environment;

const PROGRAM: &str = "rachi-layoutd";

/// The order of `next` (spec 04.2).
const CYCLE: [LayoutMode; 3] = [
    LayoutMode::Scrolling,
    LayoutMode::Tiling,
    LayoutMode::Floating,
];

#[derive(Args)]
pub struct Scope {
    /// The workspace to work on; by default the active one
    #[arg(long, value_name = "ID")]
    workspace: Option<u64>,
}

impl Scope {
    fn id(&self) -> Option<WorkspaceId> {
        self.workspace.map(WorkspaceId)
    }
}

#[derive(Subcommand)]
pub enum Command {
    /// Set the layout mode of a workspace
    Set {
        /// scrolling, tiling or floating
        #[arg(value_parser = mode)]
        mode: LayoutMode,
        #[command(flatten)]
        scope: Scope,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Print the layout mode of a workspace
    Get {
        #[command(flatten)]
        scope: Scope,
    },
    /// List the layout mode of every workspace
    List,
    /// Go to the next mode: scrolling, tiling, floating, scrolling; a mode the system cannot do is skipped
    Next {
        #[command(flatten)]
        scope: Scope,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
}

fn mode(text: &str) -> Result<LayoutMode, String> {
    serde_json::from_value(Value::String(text.to_owned()))
        .map_err(|_| format!("`{text}` is not a mode: scrolling, tiling or floating"))
}

fn name(mode: LayoutMode) -> String {
    json!(mode).as_str().unwrap_or_default().to_owned()
}

/// What `rachi layout set` and `next` print.
#[derive(Serialize, JsonSchema)]
struct Switched {
    workspace: WorkspaceId,
    mode: LayoutMode,
    previous: LayoutMode,
    changed: bool,
    dry_run: bool,
    /// The modes `next` passed because the system cannot do them.
    skipped: Vec<LayoutMode>,
}

/// What `rachi layout get` prints.
#[derive(Serialize, JsonSchema)]
struct Current {
    workspace: WorkspaceId,
    mode: LayoutMode,
}

/// What `rachi layout list` prints.
#[derive(Serialize, JsonSchema)]
struct Listing {
    workspaces: Vec<Current>,
}

impl From<WorkspaceMode> for Current {
    fn from(found: WorkspaceMode) -> Self {
        Self {
            workspace: found.workspace,
            mode: found.mode,
        }
    }
}

struct Daemon(Client);

impl Daemon {
    fn reach(environment: &Environment) -> Result<Self, AgentError> {
        if environment.relocated {
            return Err(AgentError::invalid_input(
                "rachi layout asks the layout daemon, which works on the running session: \
                 --root cannot move it",
            )
            .detail("argument", "--root"));
        }
        let socket = UserPaths::from_env()
            .and_then(|user| user.socket(topics::SERVICE))
            .ok_or_else(|| {
                AgentError::internal(format!("{PROGRAM} is not running: there is no session"))
            })?;
        Client::connect(&socket)
            .map(Self)
            .map_err(|error| match error {
                ClientError::Connection(cause) => AgentError::internal(format!(
                    "{PROGRAM} is not running ({}): {cause}",
                    socket.display()
                )),
                other => refusal(other),
            })
    }

    fn ask<Answer: DeserializeOwned>(
        &mut self,
        topic: &str,
        data: impl Serialize,
    ) -> Result<Answer, AgentError> {
        let data = serde_json::to_value(data).map_err(AgentError::internal)?;
        let answer = self.0.request(topic, data).map_err(refusal)?;
        serde_json::from_value(answer).map_err(AgentError::internal)
    }

    fn get(&mut self, scope: &Scope) -> Result<WorkspaceMode, AgentError> {
        self.ask(
            topics::GET,
            GetData {
                workspace: scope.id(),
            },
        )
    }

    fn set(
        &mut self,
        workspace: WorkspaceId,
        mode: LayoutMode,
        dry_run: bool,
    ) -> Result<WorkspaceMode, AgentError> {
        let data = SetData {
            workspace: Some(workspace),
            mode,
            dry_run,
        };
        self.ask(topics::SET, data)
    }
}

fn refusal(error: ClientError) -> AgentError {
    match error {
        ClientError::Refused(body) => AgentError::from_envelope(
            rachi_agent::ErrorEnvelope { error: body },
            &crate::errors::catalog(),
        ),
        ClientError::Protocol(error) => error,
        ClientError::Closed => AgentError::internal(format!("{PROGRAM} ended before it answered")),
        ClientError::Connection(cause) => {
            AgentError::internal(format!("the connection to {PROGRAM} broke: {cause}"))
        }
    }
}

fn switched(
    before: WorkspaceMode,
    after: WorkspaceMode,
    dry_run: bool,
    skipped: Vec<LayoutMode>,
) -> Result<Report<Value>, AgentError> {
    let changed = before.mode != after.mode;
    let text = match (changed, dry_run) {
        (false, _) => format!("workspace {} stays {}", after.workspace.0, name(after.mode)),
        (true, true) => format!(
            "would set workspace {} to {}",
            after.workspace.0,
            name(after.mode)
        ),
        (true, false) => format!("workspace {} is {}", after.workspace.0, name(after.mode)),
    };
    let data = Switched {
        workspace: after.workspace,
        mode: after.mode,
        previous: before.mode,
        changed,
        dry_run,
        skipped,
    };
    Ok(Report::ok(
        serde_json::to_value(data).map_err(AgentError::internal)?,
        text,
    ))
}

/// The modes after `from`, in the order of the cycle, `from` itself left out.
fn following(from: LayoutMode) -> impl Iterator<Item = LayoutMode> {
    let at = CYCLE
        .iter()
        .position(|candidate| *candidate == from)
        .unwrap_or(0);
    (1..CYCLE.len()).map(move |step| CYCLE[(at + step) % CYCLE.len()])
}

fn next(daemon: &mut Daemon, scope: &Scope, dry_run: bool) -> Result<Report<Value>, AgentError> {
    let before = daemon.get(scope)?;
    let mut skipped = Vec::new();
    for candidate in following(before.mode) {
        match daemon.set(before.workspace, candidate, dry_run) {
            Ok(after) => return switched(before, after, dry_run, skipped),
            Err(error) if error.code() == ExitCode::Unsupported => skipped.push(candidate),
            Err(error) => return Err(error),
        }
    }
    Err(AgentError::new(
        ids::MODULE_UNSUPPORTED,
        "the system can do no other layout mode",
    )
    .detail("module", PROGRAM))
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let mut daemon = Daemon::reach(environment)?;
    match command {
        Command::Set {
            mode,
            scope,
            dry_run,
        } => {
            let before = daemon.get(scope)?;
            let after = daemon.set(before.workspace, *mode, dry_run.dry_run)?;
            switched(before, after, dry_run.dry_run, Vec::new())
        }
        Command::Get { scope } => {
            let found = daemon.get(scope)?;
            let text = name(found.mode);
            let data = serde_json::to_value(Current::from(found)).map_err(AgentError::internal)?;
            Ok(Report::ok(data, text))
        }
        Command::List => {
            let found: Vec<WorkspaceMode> = daemon.ask(topics::LIST, json!({}))?;
            let text = found
                .iter()
                .map(|entry| format!("{}: {}", entry.workspace.0, name(entry.mode)))
                .collect::<Vec<_>>()
                .join("\n");
            let listing = Listing {
                workspaces: found.into_iter().map(Current::from).collect(),
            };
            let data = serde_json::to_value(listing).map_err(AgentError::internal)?;
            Ok(Report::ok(data, text))
        }
        Command::Next { scope, dry_run } => next(&mut daemon, scope, dry_run.dry_run),
    }
}

pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "set": output_schema::<Switched>(),
            "next": output_schema::<Switched>(),
            "get": output_schema::<Current>(),
            "list": output_schema::<Listing>(),
        },
    }))
}

/// The schema of `layouts.toml`, which `rachi-wm` owns.
pub fn file_schema() -> Result<Value, AgentError> {
    Ok(output_schema::<rachi_wm::layout::LayoutsToml>())
}
