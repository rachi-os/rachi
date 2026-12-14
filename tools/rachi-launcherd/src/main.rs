//! `rachi-launcherd`: the launcher daemon of a user.

use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use rachi_ipc::server::{Options, Server};
use rachi_launcher_core::{DEFAULT_FRECENCY_BOUND, FrecencyStore};
use rachi_launcherd::engine::{Clock, DEFAULT_DEADLINE, Engine, SharedProvider};
use rachi_launcherd::ipc::{LauncherService, rights, topics};
use rachi_launcherd::providers::apps::AppsProvider;
use rachi_launcherd::providers::calc::CalculatorProvider;
use rachi_launcherd::providers::files::FilesProvider;
use rachi_launcherd::providers::windows::{WindowsProvider, WmSocket};
use rachi_paths::{SystemPaths, UserPaths};
use rachi_plugin::ipc_gate::user_gate;
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

fn run() -> Result<(), String> {
    let user = UserPaths::from_env().ok_or("the home directory is not known: HOME is not set")?;
    let socket = user
        .socket(topics::SERVICE)
        .ok_or("there is no runtime directory: XDG_RUNTIME_DIR is not set")?;
    let frecency = FrecencyStore::open(user.launcher_frecency_file(), DEFAULT_FRECENCY_BOUND)
        .map_err(|cause| cause.to_string())?;
    let providers: Vec<SharedProvider> = vec![
        Arc::new(AppsProvider::new(user.application_dirs())),
        Arc::new(WindowsProvider::new(WmSocket::new(user.socket("wm")))),
        Arc::new(CalculatorProvider),
        Arc::new(FilesProvider::new(user.home_dir().map(ToOwned::to_owned))),
    ];
    let clock: Clock = Arc::new(now_ms);
    let engine = Engine::new(providers, frecency, clock, DEFAULT_DEADLINE);
    let service = LauncherService::new(Arc::new(engine));
    let options = Options {
        gate: user_gate(&SystemPaths::default(), rights::policy()),
        ..Options::default()
    };
    let server = Server::bind(&socket, Arc::new(service.clone()), options)
        .map_err(|cause| format!("{}: {cause}", socket.display()))?;
    service.publish_through(&server.publisher());
    let mut signals = Signals::new([SIGINT, SIGTERM]).map_err(|cause| cause.to_string())?;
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
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("rachi-launcherd: {message}");
            ExitCode::FAILURE
        }
    }
}
