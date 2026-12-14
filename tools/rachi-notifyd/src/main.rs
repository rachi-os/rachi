//! `rachi-notifyd`: the notification daemon of a user.

use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use rachi_ipc::server::{Options, Server};
use rachi_notify_core::{DEFAULT_HISTORY_BOUND, NotificationStore};
use rachi_notifyd::Daemon;
use rachi_notifyd::clock::SystemClock;
use rachi_notifyd::ipc::{NotifyService, rights, topics};
use rachi_paths::{SystemPaths, UserPaths};
use rachi_plugin::ipc_gate::user_gate;
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use zbus::block_on;
use zbus::connection::Builder;

fn run() -> Result<(), String> {
    let user = UserPaths::from_env().ok_or("the home directory is not known: HOME is not set")?;
    let socket = user
        .socket(topics::SERVICE)
        .ok_or("there is no runtime directory: XDG_RUNTIME_DIR is not set")?;
    let store = NotificationStore::open(user.notify_history_file(), DEFAULT_HISTORY_BOUND)
        .map_err(|cause| cause.to_string())?;
    let mut daemon = block_on(Daemon::serve(
        Builder::session(),
        store,
        Arc::new(SystemClock),
    ))
    .map_err(|cause| format!("the session bus: {cause}"))?;
    daemon.start_timer();
    let service = NotifyService::new(Arc::new(daemon));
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
            eprintln!("rachi-notifyd: {message}");
            ExitCode::FAILURE
        }
    }
}
