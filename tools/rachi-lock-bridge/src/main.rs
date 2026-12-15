//! `rachi-lock-bridge`: started by the QML of `rachi-lock` as a `Process`. Its standard input and
//! output are the anonymous pipes to that QML (lines, `rachi_lock_core::lines`). It owns the
//! checking child (`rachi-lock-auth`), serves `lock.sock` with the locked state, and stops the
//! unit once the QML says the session is unlocked.

mod attempts;
mod clock;
mod conversation;
#[cfg(test)]
mod fakes;
mod guard;
mod program;
mod store;

use std::io::{self, BufRead};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use rachi_auth::Verifier;
use rachi_ipc::server::{Options, Server};
use rachi_lock_core::topics::{SERVICE, UNIT};
use rachi_lock_core::{LockService, LockSignal};
use rachi_paths::UserPaths;
use rustix::process::{DumpableBehavior, set_dumpable_behavior};

use crate::attempts::Attempts;
use crate::clock::Boottime;
use crate::conversation::{Event, Source, converse};
use crate::guard::Guard;
use crate::store::FileStore;

fn main() -> ExitCode {
    // Before a line is read. The pipes to the QML are anonymous, but a pipe can be opened again
    // through the process table by whoever may look at this process: after this, no other process
    // of the user may, nor read the memory a password passes through, and a crash leaves no core
    // file. The same pipes are still open in the QML's own process (see the README).
    if set_dumpable_behavior(DumpableBehavior::NotDumpable).is_err() {
        eprintln!(
            "rachi-lock-bridge: this process could not be closed to the user's other processes"
        );
        return ExitCode::FAILURE;
    }
    let user = UserPaths::from_env();
    let Some(socket) = user.as_ref().and_then(|user| user.socket(SERVICE)) else {
        eprintln!("rachi-lock-bridge: there is no session: XDG_RUNTIME_DIR is not set");
        return ExitCode::FAILURE;
    };
    let service = Arc::new(LockService::new());
    let server = match Server::bind(&socket, service.clone(), Options::default()) {
        Ok(server) => server,
        Err(cause) => {
            eprintln!("rachi-lock-bridge: {}: {cause}", socket.display());
            return ExitCode::FAILURE;
        }
    };
    let signal = LockSignal::new(service, server.publisher());
    let stopper = server.stopper();
    let serving = thread::spawn(move || server.run());
    let unlocked = match user.and_then(|user| user.lock_attempts_file()) {
        Some(record) => serve_qml(&signal, record),
        None => false,
    };
    stopper.stop();
    let _ = serving.join();
    if unlocked {
        stop_unit();
    }
    ExitCode::SUCCESS
}

/// The lines of the QML, read on a thread so that the main one can wake up when a pause ends.
struct Pipe {
    lines: Receiver<String>,
}

impl Pipe {
    fn start() -> Self {
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self { lines }
    }
}

impl Source for Pipe {
    fn next(&mut self, wait: Option<Duration>) -> Event {
        let received = match wait {
            Some(wait) => self.lines.recv_timeout(wait),
            None => self
                .lines
                .recv()
                .map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            Ok(line) => Event::Line(line),
            Err(RecvTimeoutError::Timeout) => Event::Waited,
            Err(RecvTimeoutError::Disconnected) => Event::Closed,
        }
    }
}

/// Reads the QML until it closes the pipe or says unlocked (`true`).
fn serve_qml(signal: &LockSignal, record: PathBuf) -> bool {
    let attempts = Attempts::new(|| {
        program::auth_command()
            .ok_or_else(|| io::Error::other("the path of this program is unknown"))
            .and_then(Verifier::spawn)
    });
    let mut guard = Guard::open(Boottime, FileStore::new(record), attempts);
    converse(
        &mut Pipe::start(),
        &mut io::stdout().lock(),
        &mut guard,
        |locked| signal.set(locked),
    )
}

/// The session is unlocked, so the unit is no longer wanted: a stop is not a failure, and
/// `Restart=always` does not bring the lock back.
fn stop_unit() {
    let _ = Command::new("systemctl")
        .args(["--user", "--no-block", "stop", UNIT])
        .status();
}
