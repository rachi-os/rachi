//! `rachi-notifyd`: the notification daemon of a user.

use std::process::ExitCode;
use std::sync::Arc;

use rachi_notify_core::{DEFAULT_HISTORY_BOUND, NotificationStore};
use rachi_notifyd::Daemon;
use rachi_notifyd::clock::SystemClock;
use rachi_paths::UserPaths;
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use zbus::block_on;
use zbus::connection::Builder;

fn run() -> Result<(), String> {
    let user = UserPaths::from_env().ok_or("the home directory is not known: HOME is not set")?;
    let store = NotificationStore::open(user.notify_history_file(), DEFAULT_HISTORY_BOUND)
        .map_err(|cause| cause.to_string())?;
    let builder = Builder::session();
    let mut daemon = block_on(Daemon::serve(builder, store, Arc::new(SystemClock)))
        .map_err(|cause| format!("the session bus: {cause}"))?;
    daemon.start_timer();
    let mut signals = Signals::new([SIGINT, SIGTERM]).map_err(|cause| cause.to_string())?;
    signals.forever().next();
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
