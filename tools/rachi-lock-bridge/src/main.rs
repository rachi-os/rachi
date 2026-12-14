//! `rachi-lock-bridge`: started by the QML of `rachi-lock` as a `Process`. Its standard input and
//! output are the anonymous pipes to that QML (lines, `rachi_lock_core::lines`). It owns the
//! checking child (`rachi-lock-auth`), serves `lock.sock` with the locked state, and stops the
//! unit once the QML says the session is unlocked.

mod attempts;
mod program;

use std::io::{self, BufRead, Write};
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::thread;

use rachi_auth::Verifier;
use rachi_ipc::server::{Options, Server};
use rachi_lock_core::lines::{Answer, Request};
use rachi_lock_core::topics::{SERVICE, UNIT};
use rachi_lock_core::{LockService, LockSignal};
use rachi_paths::UserPaths;

use crate::attempts::Attempts;

fn main() -> ExitCode {
    let Some(socket) = UserPaths::from_env().and_then(|user| user.socket(SERVICE)) else {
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
    let unlocked = converse(&signal);
    stopper.stop();
    let _ = serving.join();
    if unlocked {
        stop_unit();
    }
    ExitCode::SUCCESS
}

/// Reads the QML until it closes the pipe or says unlocked (`true`).
fn converse(signal: &LockSignal) -> bool {
    let mut attempts = Attempts::new(|| {
        program::auth_command()
            .ok_or_else(|| io::Error::other("the path of this program is unknown"))
            .and_then(Verifier::spawn)
    });
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { return false };
        match Request::parse(&line) {
            Some(Request::Locked) => signal.set(true),
            Some(Request::Unlocked) => {
                signal.set(false);
                return true;
            }
            Some(Request::Check(password)) => {
                let answer = if attempts.check(password.as_bytes()) {
                    Answer::Granted
                } else {
                    Answer::Denied
                };
                if output.write_all(answer.line().as_bytes()).is_err() || output.flush().is_err() {
                    return false;
                }
            }
            None => {}
        }
    }
    false
}

/// The session is unlocked, so the unit is no longer wanted: a stop is not a failure, and
/// `Restart=always` does not bring the lock back.
fn stop_unit() {
    let _ = Command::new("systemctl")
        .args(["--user", "--no-block", "stop", UNIT])
        .status();
}
