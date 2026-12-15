//! `rachi-idled`: idle lock, screens and sleep of a user session.

use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;

use rachi_config::Config;
use rachi_idle_core::PowerSource;
use rachi_idle_daemon::commands::Commands;
use rachi_idle_daemon::message::Message;
use rachi_idle_daemon::runner::{Exit, run};
use rachi_idle_daemon::system::System;
use rachi_idle_daemon::{logind, settings, upower, wayland};
use rachi_paths::{SystemPaths, UserPaths};
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use zbus::{Connection, block_on};

const SESSION_VARIABLE: &str = "XDG_SESSION_ID";

fn run_daemon() -> Result<Exit, String> {
    let user = UserPaths::from_env().ok_or("the home directory is not known: HOME is not set")?;
    let config = Config::new(&user, &SystemPaths::default());
    let (mailbox, inbox) = mpsc::channel::<Message>();

    let bus = block_on(Connection::system()).map_err(|cause| format!("the system bus: {cause}"))?;
    let idle = wayland::connect(mailbox.clone())?;
    let current = settings::read(&config);
    let source = upower::read(&bus).unwrap_or(PowerSource::Ac);
    let session = logind::session_path(&bus, std::env::var(SESSION_VARIABLE).ok().as_deref())
        .map_err(|cause| format!("the session of logind: {cause}"))?;
    logind::watch_sleep(&bus, mailbox.clone())
        .map_err(|cause| format!("logind PrepareForSleep: {cause}"))?;
    logind::watch_lock(&bus, &session, mailbox.clone())
        .map_err(|cause| format!("logind Lock: {cause}"))?;
    upower::watch(bus.clone(), mailbox.clone());
    settings::watch(config, mailbox.clone(), current);

    let mut signals = Signals::new([SIGINT, SIGTERM]).map_err(|cause| cause.to_string())?;
    let stop = mailbox.clone();
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            let _ = stop.send(Message::Stop);
        }
    });

    let mut system = System::new(Box::new(idle), bus, Commands::default(), mailbox);
    Ok(run(current, source, &mut system, &inbox))
}

fn main() -> ExitCode {
    match run_daemon() {
        Ok(Exit::Stopped) => ExitCode::SUCCESS,
        Ok(Exit::CompositorGone) => {
            eprintln!("rachi-idled: the compositor went away");
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("rachi-idled: {message}");
            ExitCode::FAILURE
        }
    }
}
