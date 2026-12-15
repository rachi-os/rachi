//! `rachi lock`: lock the session and return only when it is locked (22.2, 22.1).
//!
//! The order is the point: take a logind sleep inhibitor (delay), start `rachi-lock.service`, wait until
//! the lock process reports `locked` on `lock.sock` (the compositor confirmed `ext-session-lock-v1`),
//! release the inhibitor, return. A caller that goes on to suspend (`rachi-idled` before sleep) may do so
//! the moment this returns. No logind means no inhibitor, not no lock.

mod inhibitor;
mod unit;

use std::time::Duration;

use clap::Args;
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_lock_core::topics::{SERVICE, UNIT};
use rachi_paths::UserPaths;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Environment;
use inhibitor::Inhibitor;

/// Long enough for a cold start of Quickshell, short enough for a script to notice a lock that is stuck.
const DEFAULT_TIMEOUT_MS: u64 = 10_000;

#[derive(Args)]
pub struct Arguments {
    /// How long to wait for the lock to report `locked`, in milliseconds
    #[arg(long, value_name = "MS", default_value_t = DEFAULT_TIMEOUT_MS)]
    timeout_ms: u64,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

/// What `rachi lock` prints.
#[derive(Serialize, JsonSchema)]
struct Locked {
    /// The session is locked: the lock process reported it. `false` only under `--dry-run`.
    locked: bool,
    /// A logind sleep inhibitor was held until the lock was confirmed.
    inhibitor: bool,
    /// How long the wait for `locked` took, in milliseconds; absent under `--dry-run`.
    waited_ms: Option<u64>,
    dry_run: bool,
}

pub fn run(arguments: &Arguments, environment: &Environment) -> Result<Report<Value>, AgentError> {
    if environment.relocated {
        return Err(AgentError::invalid_input(
            "this command locks the running session: --root cannot move it",
        )
        .detail("argument", "--root"));
    }
    let socket = UserPaths::from_env()
        .and_then(|user| user.socket(SERVICE))
        .ok_or_else(|| AgentError::internal("there is no session: XDG_RUNTIME_DIR is not set"))?;
    let report = if arguments.dry_run.dry_run {
        Locked {
            locked: false,
            inhibitor: false,
            waited_ms: None,
            dry_run: true,
        }
    } else {
        let held = Inhibitor::take();
        unit::start()?;
        let waited = unit::wait_locked(&socket, Duration::from_millis(arguments.timeout_ms))?;
        let inhibitor = held.is_some();
        if let Some(held) = held {
            held.release();
        }
        Locked {
            locked: true,
            inhibitor,
            waited_ms: Some(u64::try_from(waited.as_millis()).unwrap_or(u64::MAX)),
            dry_run: false,
        }
    };
    let text = match (report.dry_run, report.inhibitor) {
        (true, _) => {
            format!("would hold a sleep inhibitor, start {UNIT} and wait until it is locked")
        }
        (false, true) => "locked".to_owned(),
        (false, false) => "locked (no sleep inhibitor: logind did not give one)".to_owned(),
    };
    Ok(Report::ok(
        serde_json::to_value(&report).map_err(AgentError::internal)?,
        text,
    ))
}

pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({ "commands": { "lock": output_schema::<Locked>() } }))
}
