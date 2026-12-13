//! `agentctl daemon`: the long-running part of agentctl.
//!
//! It holds the service (and so the master key, in memory only) behind one lock, answers the
//! methods of `methods` on a unix socket of `rachi-ipc` (`socket`), and runs the timer
//! (`timers`) that collects limits and ticks the auto-switch loop. Its seams are the real
//! ones: plans are run as processes, notifications go through `notify-send`, inactive logins
//! are renewed with `claude auth status`. Windows stay empty until the window manager
//! brings `wm.focus`.
//!
//! The key is read from the key source at the start. When that fails (the keyring is not
//! open yet) the daemon keeps running, answers `service.locked` where a key is needed, and
//! tries again at every collection or on the `unlock` method.

pub mod client;
mod methods;
mod shared;
pub mod socket;
#[cfg(test)]
pub(crate) mod tests;
mod timers;

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};

use agentctl_providers::claude_code::sessions::Launcher;
use rachi_agent::AgentError;
use rachi_ipc::server::{Options, Server, Stopper};
use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::context::Context;
use crate::real::{ClaudeRenewer, NotifySend, Pressed, ProcessRunner};
use crate::service::{Outside, service_with};
use agentctl_core::daemon::errors::ALREADY_RUNNING;
use shared::Daemon;

pub use shared::STATUS_TOPIC;
pub use timers::Pace;

/// A daemon that is up: its socket is bound and its threads run. `stop` or `wait` ends them
/// all; nothing is left running after either returns.
pub struct Running {
    daemon: Arc<Daemon>,
    socket: PathBuf,
    status_file: PathBuf,
    stopper: Stopper,
    server: Option<JoinHandle<()>>,
    timers: Option<(Sender<()>, JoinHandle<()>)>,
    followups: Option<JoinHandle<()>>,
}

/// Starts the daemon for `context`. `pace` is how often the timer looks at the clock and asks a locked key again.
pub fn start(context: &Context, pace: Pace) -> Result<Running, AgentError> {
    let path = context.environment.get("PATH").cloned().unwrap_or_default();
    let (pressed_sender, pressed_receiver) = mpsc::channel::<Pressed>();
    let claude = Launcher::detect(&context.environment).claude;
    let service = service_with(
        context,
        Outside {
            runner: Box::new(ProcessRunner::new(&path)),
            notifier: Box::new(NotifySend::new(&path, pressed_sender)),
            renewer: Box::new(ClaudeRenewer::new(&claude, &path)),
        },
    );
    let daemon = Arc::new(Daemon::new(
        service,
        context.environment.clone(),
        context.paths.clone(),
    ));
    if let Err(error) = daemon.unlock_from_source() {
        eprintln!("agentctl daemon: starts locked: {error}");
    }

    let socket = socket::socket_path(&context.environment, &context.paths);
    let server = Server::bind(&socket, daemon.clone(), Options::default()).map_err(|cause| {
        if cause.kind() == io::ErrorKind::AddrInUse {
            AgentError::new(
                ALREADY_RUNNING,
                format!("another daemon answers on {}", socket.display()),
            )
        } else {
            AgentError::internal(format!("bind {}: {cause}", socket.display()))
        }
    })?;
    daemon.set_publisher(server.publisher());
    let stopper = server.stopper();

    let (stop_timers, timers_stopped) = mpsc::channel();
    let timer_daemon = daemon.clone();
    let timers = thread::spawn(move || timers::run(&timer_daemon, &timers_stopped, pace));
    let weak: Weak<Daemon> = Arc::downgrade(&daemon);
    let followups = thread::spawn(move || {
        for pressed in pressed_receiver {
            if let Some(daemon) = weak.upgrade() {
                daemon.pressed(&pressed);
            }
        }
    });
    let serving = thread::spawn(move || server.run());

    Ok(Running {
        daemon,
        socket,
        status_file: context.paths.runtime_dir.join("status.json"),
        stopper,
        server: Some(serving),
        timers: Some((stop_timers, timers)),
        followups: Some(followups),
    })
}

impl Running {
    pub fn socket(&self) -> &PathBuf {
        &self.socket
    }

    #[cfg(test)]
    /// Ends the daemon: no more connections, the timer stopped, the key wiped, `status.json`
    /// and the socket removed.
    pub fn stop(self) {
        self.stopper.stop();
        self.wait();
    }

    /// Waits until the daemon is stopped from another thread (a signal, or `stop`'s
    /// stopper), then tears everything down.
    pub fn wait(mut self) {
        if let Some(server) = self.server.take() {
            drop(server.join());
        }
        if let Some((stop, timers)) = self.timers.take() {
            let _ = stop.send(());
            drop(timers.join());
        }
        self.daemon.lock();
        drop(std::fs::remove_file(&self.status_file));
        let Self {
            daemon, followups, ..
        } = self;
        drop(daemon);
        if let Some(followups) = followups {
            drop(followups.join());
        }
    }

    /// What ends `wait` from another thread.
    pub fn stopper(&self) -> Stopper {
        self.stopper.clone()
    }
}

/// The `daemon` command: runs until SIGTERM or SIGINT.
pub fn run(context: &Context) -> Result<(), AgentError> {
    let running = start(context, Pace::REAL)?;
    eprintln!(
        "agentctl daemon: listening on {}",
        running.socket().display()
    );
    let mut signals = Signals::new([SIGTERM, SIGINT]).map_err(AgentError::internal)?;
    let handle = signals.handle();
    let stopper = running.stopper();
    let listener = thread::spawn(move || {
        if signals.forever().next().is_some() {
            stopper.stop();
        }
    });
    running.wait();
    handle.close();
    drop(listener.join());
    Ok(())
}
