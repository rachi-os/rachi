//! `rachi-wmd`: the window-manager daemon of a user.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use clap::Parser;
use rachi_agent::{AgentError, OutputFlags, emit};
use rachi_host::RealHost;
use rachi_ipc::server::{Options, Server};
use rachi_paths::SystemPaths;
use rachi_paths::UserPaths;
use rachi_plugin::ipc_gate::user_gate;
use rachi_wmd::choice::{DevCompositor, choose};
use rachi_wmd::layoutd;
use rachi_wmd::relay::Timing;
use rachi_wmd::rights;
use rachi_wmd::service::Wmd;
use rachi_wmd::supervise::Supervisor;
use rachi_wmd::topics::SERVICE;
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

#[derive(Parser)]
#[command(
    name = "rachi-wmd",
    version,
    about = "Answers the wm.* topics for the programs of one user"
)]
struct Cli {
    #[command(flatten)]
    output: OutputFlags,
    /// Make the socket here instead of in the runtime directory of the user
    #[arg(long, value_name = "PATH")]
    socket: Option<PathBuf>,
    /// Serve this compositor of tests and development
    #[arg(long, value_enum, value_name = "NAME")]
    dev_compositor: Option<DevCompositor>,
    /// Read the module lists under this root instead of the system's (tests)
    #[arg(long, value_name = "DIR")]
    root: Option<PathBuf>,
    /// Stop when the compositor has not answered for this many seconds
    #[arg(long, value_name = "SECONDS", default_value_t = 30)]
    gone_after: u64,
    /// Do not start and supervise `rachi-layoutd` (tests)
    #[arg(long)]
    no_layoutd: bool,
}

fn run(cli: &Cli) -> Result<(), AgentError> {
    let system = cli
        .root
        .as_ref()
        .map_or_else(SystemPaths::default, SystemPaths::new);
    let compositor = choose(cli.dev_compositor, &mut RealHost, &system)?;
    let path = match &cli.socket {
        Some(path) => path.clone(),
        None => UserPaths::from_env()
            .and_then(|user| user.socket(SERVICE))
            .ok_or_else(|| {
                AgentError::invalid_input(
                    "there is no runtime directory (XDG_RUNTIME_DIR): name the socket with --socket",
                )
            })?,
    };
    let wmd = Wmd::new(compositor);
    let options = Options {
        gate: user_gate(&system, rights::policy()),
        ..Options::default()
    };
    let server = Server::bind(&path, Arc::new(wmd.clone()), options)
        .map_err(|cause| AgentError::internal(format!("{}: {cause}", path.display())))?;
    wmd.publish_through(&server.publisher())?;
    wmd.stop_when_gone(Timing::gone_after(Duration::from_secs(cli.gone_after)), {
        let stopper = server.stopper();
        move || stopper.stop()
    })?;
    let _layoutd = (!cli.no_layoutd)
        .then(|| layoutd::plan(cli.root.as_deref(), cli.dev_compositor))
        .flatten()
        .map(|plan| Supervisor::start("rachi-layoutd", plan));
    let mut signals = Signals::new([SIGINT, SIGTERM]).map_err(AgentError::internal)?;
    let stopper = server.stopper();
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            stopper.stop();
        }
    });
    server.run();
    Ok(())
}

fn main() -> ExitCode {
    let cli = match rachi_agent::parse::<Cli>() {
        Ok(cli) => cli,
        Err(code) => return code.into(),
    };
    match run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => emit::<()>(Err(error), cli.output.json).into(),
    }
}
