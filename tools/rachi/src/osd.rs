//! `rachi osd emit …`: a TEST publisher of the `osd.*` topic (05.1). Hidden from the help and
//! compiled into debug builds only, like `--root`.
//!
//! No daemon owns `osd.sock` yet and no real source of volume or brightness exists (M9, owner 5),
//! so the command is its own short-lived owner: it binds `osd.sock`, publishes one event through the
//! rate-limited publisher, keeps serving for `--hold-ms` so a subscriber can connect and read the
//! state, and goes. `--dry-run` says what it would publish and binds nothing.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report};
use rachi_ipc::server::{Options, Server};
use rachi_osd_core::{IpcSink, Limits, OsdEvent, OsdPublisher, OsdService, Percent, SystemClock};
use rachi_paths::UserPaths;
use serde::Serialize;
use serde_json::Value;

use crate::Environment;

#[derive(Subcommand)]
pub enum Command {
    /// TEST ONLY: serve `osd.sock` for a while with one event published
    Emit(Emit),
}

#[derive(Args)]
pub struct Emit {
    #[command(subcommand)]
    event: Which,
    /// How long to keep serving, in milliseconds, so a subscriber can read the state
    #[arg(long, global = true, value_name = "MS", default_value_t = 2000)]
    hold_ms: u64,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Subcommand)]
enum Which {
    /// A volume change
    Volume {
        /// 0 to 100
        level: u8,
        #[arg(long)]
        muted: bool,
        #[arg(long)]
        device: Option<String>,
    },
    /// A brightness change
    Brightness {
        /// 0 to 100
        level: u8,
        #[arg(long)]
        device: Option<String>,
    },
    /// A change of the keyboard layout
    Layout {
        /// The layout, as in `input.toml`
        name: String,
        /// The short label to show
        short: String,
    },
}

/// What `rachi osd emit` prints.
#[derive(Serialize)]
struct Emitted {
    event: OsdEvent,
    /// The socket that was served; absent under `--dry-run`.
    socket: Option<String>,
    dry_run: bool,
}

fn level_of(level: u8) -> Result<Percent, AgentError> {
    Percent::new(level).ok_or_else(|| {
        AgentError::invalid_input(format!("{level} is not a level: 0 to 100"))
            .detail("argument", "level")
            .detail("value", level.to_string())
    })
}

impl Which {
    fn event(&self) -> Result<OsdEvent, AgentError> {
        Ok(match self {
            Self::Volume {
                level,
                muted,
                device,
            } => OsdEvent::Volume {
                level: level_of(*level)?,
                muted: *muted,
                device: device.clone(),
            },
            Self::Brightness { level, device } => OsdEvent::Brightness {
                level: level_of(*level)?,
                device: device.clone(),
            },
            Self::Layout { name, short } => OsdEvent::Layout {
                name: name.clone(),
                short: short.clone(),
            },
        })
    }
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let Command::Emit(emit) = command;
    let event = emit.event.event()?;
    let dry_run = emit.dry_run.dry_run;
    let socket = if dry_run {
        None
    } else {
        Some(serve(
            &event,
            Duration::from_millis(emit.hold_ms),
            environment,
        )?)
    };
    let text = format!(
        "{} {}",
        if dry_run {
            "would publish"
        } else {
            "published"
        },
        serde_json::to_string(&event).map_err(AgentError::internal)?
    );
    let emitted = Emitted {
        event,
        socket,
        dry_run,
    };
    Ok(Report::ok(
        serde_json::to_value(&emitted).map_err(AgentError::internal)?,
        text,
    ))
}

fn serve(
    event: &OsdEvent,
    hold: Duration,
    environment: &Environment,
) -> Result<String, AgentError> {
    if environment.relocated {
        return Err(AgentError::invalid_input(
            "this command serves a socket of the running session: --root cannot move it",
        )
        .detail("argument", "--root"));
    }
    let path = UserPaths::from_env()
        .and_then(|user| user.socket(rachi_osd_core::topics::SERVICE))
        .ok_or_else(|| AgentError::internal("there is no session: XDG_RUNTIME_DIR is not set"))?;
    let service = Arc::new(OsdService::new());
    let server = Server::bind(&path, service.clone(), Options::default())
        .map_err(|cause| AgentError::internal(format!("{}: {cause}", path.display())))?;
    let mut publisher = OsdPublisher::new(
        SystemClock::new(),
        IpcSink::new(service, server.publisher()),
        Limits::default(),
    );
    publisher.publish(event.clone());
    while let Some(wait) = publisher.next_due() {
        thread::sleep(wait);
        publisher.flush();
    }
    let stopper = server.stopper();
    thread::spawn(move || {
        thread::sleep(hold);
        stopper.stop();
    });
    server.run();
    Ok(path.display().to_string())
}
