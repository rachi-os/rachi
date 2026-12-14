//! Starting `rachi-lock.service` and waiting for the lock process to say `locked`.

use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use rachi_agent::AgentError;
use rachi_ipc::client::Client;
use rachi_lock_core::errors::{START_FAILED, TIMEOUT};
use rachi_lock_core::service::LockState;
use rachi_lock_core::topics::{STATE, UNIT};
use serde_json::json;

/// How often the state is asked while the lock comes up.
const POLL: Duration = Duration::from_millis(50);

/// `systemctl --user start`: a unit that already runs stays as it is.
pub fn start() -> Result<(), AgentError> {
    let output = Command::new("systemctl")
        .args(["--user", "start", UNIT])
        .output()
        .map_err(|cause| failed(&cause.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    Err(failed(String::from_utf8_lossy(&output.stderr).trim()))
}

fn failed(reason: &str) -> AgentError {
    AgentError::new(START_FAILED, format!("{UNIT} did not start: {reason}"))
        .detail("reason", reason)
}

/// Asks `lock.state` until it says locked, reconnecting while the socket is not there yet or the
/// process behind it restarts. `Ok` is how long it took.
pub fn wait_locked(socket: &Path, limit: Duration) -> Result<Duration, AgentError> {
    let started = Instant::now();
    loop {
        if is_locked(socket) {
            return Ok(started.elapsed());
        }
        if started.elapsed() >= limit {
            return Err(AgentError::new(
                TIMEOUT,
                format!(
                    "the lock did not report locked in {} ms; the screen may not be locked",
                    limit.as_millis()
                ),
            )
            .detail("timeout_ms", json!(limit.as_millis())));
        }
        thread::sleep(POLL);
    }
}

fn is_locked(socket: &Path) -> bool {
    Client::connect(socket)
        .and_then(|mut client| client.request(STATE, json!({})))
        .ok()
        .and_then(|state| serde_json::from_value::<LockState>(state).ok())
        .is_some_and(|state| state.locked)
}
