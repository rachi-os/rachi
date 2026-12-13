//! `rachi-layoutd`: the layout daemon of a user.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use clap::Parser;
use rachi_agent::{AgentError, OutputFlags, emit};
use rachi_host::RealHost;
use rachi_ipc::server::{Options, Server};
use rachi_layoutd::persistence::{self, SAVE_EVERY};
use rachi_layoutd::service::Layoutd;
use rachi_layoutd::topics::SERVICE;
use rachi_paths::{SystemPaths, UserPaths};
use rachi_wm::Compositor;
use rachi_wm::layout::{LayoutsToml, State};
use rachi_wm_runtime::choice::{DevCompositor, choose};
use rachi_wm_runtime::relay::{self, Timing};
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

#[derive(Parser)]
#[command(
    name = "rachi-layoutd",
    version,
    about = "Keeps the layout of the workspaces of one user and answers the layout.* topics"
)]
struct Cli {
    #[command(flatten)]
    output: OutputFlags,
    /// Make the socket here instead of in the runtime directory of the user
    #[arg(long, value_name = "PATH")]
    socket: Option<PathBuf>,
    /// Keep the positions here instead of in the state directory of the user
    #[arg(long, value_name = "PATH")]
    positions: Option<PathBuf>,
    /// Read the modes of the workspaces here instead of `layouts.toml` in the configuration directory of the user
    #[arg(long, value_name = "PATH")]
    layouts: Option<PathBuf>,
    /// Serve this compositor of tests and development
    #[arg(long, value_enum, value_name = "NAME")]
    dev_compositor: Option<DevCompositor>,
    /// Read the module lists under this root instead of the system's (tests)
    #[arg(long, value_name = "DIR")]
    root: Option<PathBuf>,
    /// Stop when the compositor has not answered for this many seconds
    #[arg(long, value_name = "SECONDS", default_value_t = 30)]
    gone_after: u64,
}

fn user_path(
    explicit: Option<&PathBuf>,
    from_user: impl FnOnce(&UserPaths) -> Option<PathBuf>,
    what: &str,
    flag: &str,
) -> Result<PathBuf, AgentError> {
    match explicit {
        Some(path) => Ok(path.clone()),
        None => UserPaths::from_env()
            .and_then(|user| from_user(&user))
            .ok_or_else(|| {
                AgentError::invalid_input(format!(
                    "there is no home or runtime directory for the {what}: name it with {flag}"
                ))
            }),
    }
}

/// `layouts.toml`: a missing file is the defaults, a file that does not
/// read is said on stderr and also the defaults (`rachi config validate`
/// names the line); a daemon that dies over it would leave no layout at all.
fn read_layouts(explicit: Option<&PathBuf>) -> LayoutsToml {
    let path = explicit
        .cloned()
        .or_else(|| UserPaths::from_env().map(|user| user.config_dir().join("layouts.toml")));
    let Some(text) = path.and_then(|path| std::fs::read_to_string(path).ok()) else {
        return LayoutsToml::default();
    };
    LayoutsToml::parse_checked(&text).unwrap_or_else(|error| {
        eprintln!(
            "rachi-layoutd: layouts.toml is not used: {}",
            error.message()
        );
        LayoutsToml::default()
    })
}

fn run(cli: &Cli) -> Result<(), AgentError> {
    let system = cli
        .root
        .as_ref()
        .map_or_else(SystemPaths::default, SystemPaths::new);
    let compositor: Arc<dyn Compositor> =
        Arc::from(choose(cli.dev_compositor, &mut RealHost, &system)?);
    let socket = user_path(
        cli.socket.as_ref(),
        |user| user.socket(SERVICE),
        "socket",
        "--socket",
    )?;
    let positions = user_path(
        cli.positions.as_ref(),
        |user| Some(user.layout_positions()),
        "positions",
        "--positions",
    )?;
    let layouts = read_layouts(cli.layouts.as_ref());
    let base = State::new(layouts.default_mode()).with_rows(layouts.workspace);
    let state = persistence::load_into(base, &positions, |warning| {
        eprintln!("rachi-layoutd: {warning}");
    });
    let state = Arc::new(Mutex::new(state));
    let daemon_compositor = Arc::clone(&compositor);
    let daemon = Layoutd::new(compositor, Arc::clone(&state));
    let server = Server::bind(&socket, Arc::new(daemon.clone()), Options::default())
        .map_err(|cause| AgentError::internal(format!("{}: {cause}", socket.display())))?;
    daemon.run_through(&server.publisher(), Timing::default())?;
    let gone_after = Duration::from_secs(cli.gone_after);
    let watched = Arc::clone(&daemon_compositor);
    let stopper = server.stopper();
    thread::spawn(move || {
        relay::watch_presence(
            || watched.workspaces().is_ok(),
            || stopper.stop(),
            Timing::gone_after(gone_after),
        );
    });
    persistence::save_in_background(Arc::clone(&state), positions.clone(), SAVE_EVERY);
    let mut signals = Signals::new([SIGINT, SIGTERM]).map_err(AgentError::internal)?;
    let stopper = server.stopper();
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            stopper.stop();
        }
    });
    server.run();
    persistence::save_if_changed(&state, &positions, &mut RealHost);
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
