//! Keeps one child process running: started with the daemon, restarted with a
//! growing pause when it dies or exits non-zero, stopped with the daemon
//! (SIGTERM, then a kill once the grace has passed).
//!
//! A child that exits with status 0 has finished on purpose and is not
//! started again. A pause is forgotten once a child has lived `HEALTHY_AFTER`.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};

pub const BACKOFF_START: Duration = Duration::from_millis(100);
pub const BACKOFF_MAX: Duration = Duration::from_secs(5);
pub const STOP_GRACE: Duration = Duration::from_secs(3);
const HEALTHY_AFTER: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(25);

/// What to run and how long it may take to stop.
#[derive(Clone, Debug)]
pub struct Plan {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub grace: Duration,
}

impl Plan {
    pub fn new(program: PathBuf, args: Vec<OsString>) -> Self {
        Self {
            program,
            args,
            grace: STOP_GRACE,
        }
    }
}

/// The pause after the `failures`-th failure in a row: 100 ms, doubled, at most 5 s.
pub fn backoff(failures: u32) -> Duration {
    let doubled = BACKOFF_START.saturating_mul(1u32 << failures.saturating_sub(1).min(16));
    doubled.min(BACKOFF_MAX)
}

/// The thread that supervises; stopping it (or dropping it) stops the child.
pub struct Supervisor {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Supervisor {
    pub fn start(name: &'static str, plan: Plan) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = thread::spawn(move || supervise(name, &plan, &flag));
        Self {
            stop,
            thread: Some(thread),
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

fn supervise(name: &str, plan: &Plan, stop: &AtomicBool) {
    let mut failures = 0u32;
    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        match Command::new(&plan.program).args(&plan.args).spawn() {
            Ok(mut child) => {
                let Some(status) = wait_or_stop(&mut child, plan.grace, stop) else {
                    return;
                };
                if status.success() {
                    return;
                }
                eprintln!("rachi-wmd: {name} ended with {status}");
                failures = if started.elapsed() >= HEALTHY_AFTER {
                    1
                } else {
                    failures + 1
                };
            }
            Err(cause) => {
                eprintln!(
                    "rachi-wmd: {name} ({}) did not start: {cause}",
                    plan.program.display()
                );
                failures += 1;
            }
        }
        sleep_unless_stopped(backoff(failures), stop);
    }
}

/// The exit status, or `None` when the stop came first (the child is gone then).
fn wait_or_stop(
    child: &mut Child,
    grace: Duration,
    stop: &AtomicBool,
) -> Option<std::process::ExitStatus> {
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if stop.load(Ordering::SeqCst) {
            terminate(child, grace);
            return None;
        }
        thread::sleep(POLL);
    }
}

fn terminate(child: &mut Child, grace: Duration) {
    if let Some(pid) = Pid::from_raw(i32::try_from(child.id()).unwrap_or(0)) {
        let _ = kill_process(pid, Signal::TERM);
    }
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        thread::sleep(POLL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn sleep_unless_stopped(pause: Duration, stop: &AtomicBool) {
    let deadline = Instant::now() + pause;
    while Instant::now() < deadline && !stop.load(Ordering::SeqCst) {
        thread::sleep(POLL.min(pause));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pause_doubles_from_100_ms_up_to_5_s() {
        let pauses: Vec<u128> = (1..=8)
            .map(|failure| backoff(failure).as_millis())
            .collect();
        assert_eq!(pauses, [100, 200, 400, 800, 1600, 3200, 5000, 5000]);
    }
}
