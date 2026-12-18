//! `rachi wm`: the compositors installed, the one the session starts, what
//! each can do, and what the running one holds.
//!
//! `list`, `info` and `caps` read the module registry (`caps` asks `rachi-wmd`
//! first when it runs, which knows the compositor it really talks to); `state`
//! needs the daemon; `set-default` writes `greeter.toml` (spec 22.1) under the
//! guard of `rachi-tx`.

mod compositors;
pub(crate) mod generate;
mod greeter;

use clap::Subcommand;
use rachi_agent::{AgentError, DryRunFlag, Report, ids, output_schema};
use rachi_config::Wm;
use rachi_wm::{Output, Window, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Environment;
use crate::daemon::Connection;
use crate::system_change::guard_system;
use compositors::{Compositor, installed, not_installed, resolve};
use greeter::{FALLBACK, Greeter};

const PROGRAM: &str = "rachi-wmd";
const SERVICE: &str = "wm";

#[derive(Subcommand)]
pub enum Command {
    /// List the installed compositors and the default one
    List,
    /// Describe one compositor: the contract it speaks and its capabilities
    Info {
        /// The compositor, `niri` or `wm.niri`
        wm: String,
    },
    /// The capabilities of the compositor the session runs
    Caps,
    /// The outputs, workspaces and windows of the running session
    State,
    /// Choose the compositor the session starts
    SetDefault {
        /// The compositor, `niri` or `wm.niri`
        wm: String,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
    /// Make the compositor's own files from `wm.toml` and `layouts.toml`
    Generate {
        /// Leave the user's `wm.toml` out: write what the defaults make
        #[arg(long)]
        defaults: bool,
        #[command(flatten)]
        dry_run: DryRunFlag,
    },
}

/// What `rachi wm list` prints.
#[derive(Serialize, JsonSchema)]
struct Listing {
    default: String,
    wms: Vec<Compositor>,
}

/// What `wm.caps` answers.
#[derive(Deserialize)]
struct WmCaps {
    module: String,
    contract: u32,
    caps: Vec<String>,
}

/// What `rachi wm caps` prints.
#[derive(Serialize, JsonSchema)]
struct Capabilities {
    /// The address of the compositor, `wm.<id>`.
    wm: String,
    contract: u32,
    caps: Vec<String>,
    /// `daemon`: the running compositor said so; `registry`: its manifest.
    source: Source,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Source {
    Daemon,
    Registry,
}

/// What `rachi wm state` prints.
#[derive(Serialize, JsonSchema)]
struct State {
    wm: String,
    contract: u32,
    workspaces: Vec<Workspace>,
    windows: Vec<Window>,
    outputs: Vec<Output>,
}

/// What `rachi wm set-default` prints.
#[derive(Serialize, JsonSchema)]
struct Chosen {
    wm: String,
    previous: String,
    changed: bool,
    dry_run: bool,
}

pub(crate) fn printed(data: &impl Serialize) -> Result<Value, AgentError> {
    serde_json::to_value(data).map_err(AgentError::internal)
}

fn greeter(environment: &Environment) -> Result<Greeter, AgentError> {
    let mut host = environment.reader();
    Greeter::read(&mut *host, &environment.system.greeter_toml())
}

pub(crate) fn default_wm(environment: &Environment) -> Result<String, AgentError> {
    Ok(greeter(environment)?
        .wm()
        .unwrap_or(FALLBACK)
        .trim_start_matches("wm.")
        .to_owned())
}

fn list(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let default = default_wm(environment)?;
    let wms: Vec<Compositor> = installed(environment)?
        .iter()
        .map(|module| Compositor::of(module, &default))
        .collect();
    let text = wms
        .iter()
        .map(|wm| format!("{}{}", wm.id, if wm.default { " (default)" } else { "" }))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Report::ok(printed(&Listing { default, wms })?, text))
}

fn info(wm: &str, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let id = resolve(wm)?;
    let default = default_wm(environment)?;
    let module = installed(environment)?
        .into_iter()
        .find(|module| module.manifest.id == id)
        .ok_or_else(|| not_installed(id))?;
    let described = Compositor::of(&module, &default);
    let text = format!(
        "{}: contract {}, caps {}",
        described.address,
        described.contract,
        described.caps.join(", ")
    );
    Ok(Report::ok(printed(&described)?, text))
}

fn running(environment: &Environment) -> Option<Connection> {
    Connection::reach(environment, SERVICE, PROGRAM).ok()
}

fn capabilities(environment: &Environment) -> Result<Capabilities, AgentError> {
    Ok(match running(environment) {
        Some(mut daemon) => {
            let said: WmCaps = daemon.ask("wm.caps", json!({}))?;
            Capabilities {
                wm: said.module,
                contract: said.contract,
                caps: said.caps,
                source: Source::Daemon,
            }
        }
        None => {
            let id = default_wm(environment)?;
            let module = installed(environment)?
                .into_iter()
                .find(|module| module.manifest.id == id)
                .ok_or_else(|| not_installed(&id))?;
            Capabilities {
                wm: module.manifest.address(),
                contract: module.manifest.contract,
                caps: module.manifest.caps,
                source: Source::Registry,
            }
        }
    })
}

/// The capabilities of the compositor the session runs, as `rachi wm caps` names them.
pub(crate) fn active_caps(environment: &Environment) -> Result<Vec<String>, AgentError> {
    capabilities(environment).map(|found| found.caps)
}

fn caps(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let found = capabilities(environment)?;
    let text = found.caps.join("\n");
    Ok(Report::ok(printed(&found)?, text))
}

fn state(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let mut daemon = Connection::reach(environment, SERVICE, PROGRAM)?;
    let said: WmCaps = daemon.ask("wm.caps", json!({}))?;
    let found = State {
        wm: said.module,
        contract: said.contract,
        workspaces: daemon.ask("wm.workspaces", json!({}))?,
        windows: daemon.ask("wm.windows", json!({}))?,
        outputs: daemon.ask("wm.outputs", json!({}))?,
    };
    let text = format!(
        "{}: {} output(s), {} workspace(s), {} window(s)",
        found.wm,
        found.outputs.len(),
        found.workspaces.len(),
        found.windows.len()
    );
    Ok(Report::ok(printed(&found)?, text))
}

fn needs_root() -> AgentError {
    AgentError::new(
        ids::AUTH_REQUIRED,
        "this changes the system's greeter.toml: run it as root (the polkit way comes with the helper)",
    )
}

fn set_default(
    wm: &str,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let id = resolve(wm)?;
    if environment.reader().effective_uid() != 0 {
        return Err(needs_root());
    }
    let mut file = greeter(environment)?;
    let previous = file.wm().unwrap_or(FALLBACK).to_owned();
    let changed = file.set(id);
    if changed && !dry_run {
        guard_system(environment, file.path())?;
        file.write(&mut *environment.host()?)?;
    }
    let text = match (changed, dry_run) {
        (false, _) => format!("{id} is the default already"),
        (true, true) => format!("would make {id} the default"),
        (true, false) => format!("{id} is the default"),
    };
    let chosen = Chosen {
        wm: id.to_owned(),
        previous,
        changed,
        dry_run,
    };
    Ok(Report::ok(printed(&chosen)?, text))
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::List => list(environment),
        Command::Info { wm } => info(wm, environment),
        Command::Caps => caps(environment),
        Command::State => state(environment),
        Command::SetDefault { wm, dry_run } => set_default(wm, dry_run.dry_run, environment),
        Command::Generate { defaults, dry_run } => {
            generate::run(*defaults, dry_run.dry_run, environment)
        }
    }
}

/// The schema of `wm.toml` as far as the generator of the compositor's
/// configuration reads it, and of what each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "files": { "wm": output_schema::<Wm>() },
        "commands": {
            "list": output_schema::<Listing>(),
            "info": output_schema::<Compositor>(),
            "caps": output_schema::<Capabilities>(),
            "state": output_schema::<State>(),
            "set-default": output_schema::<Chosen>(),
            "generate": output_schema::<generate::Generation>(),
        },
    }))
}
