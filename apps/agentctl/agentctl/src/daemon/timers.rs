//! The timer of the daemon: collects limits and ticks the auto-switch loop on the intervals
//! of the policy.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::shared::Daemon;

/// How often the timer looks at the clock. The policy's intervals are checked against it, so
/// a changed interval takes effect within a poll.
pub const POLL: Duration = Duration::from_secs(2);

/// Runs until `stop` gets a message or is dropped. Both passes first run after one poll, so
/// a daemon that has just started (and may just have been unlocked) is not hit at once.
///
/// The passes take the service's lock for their whole length, network calls included: the
/// service makes those calls inside its methods, so the lock cannot be let go meanwhile.
pub fn run(daemon: &Daemon, stop: &Receiver<()>, poll: Duration) {
    let mut collect_due = Instant::now() + poll;
    let mut tick_due = collect_due;
    loop {
        let now = Instant::now();
        let (collect_every, tick_every) = daemon.intervals();
        if now >= collect_due {
            // Locked: ask the key source again at the next poll, not minutes later.
            collect_due = now
                + if daemon.collect_pass() {
                    collect_every
                } else {
                    poll
                };
        }
        if now >= tick_due {
            tick_due = now + tick_every;
            daemon.tick_pass();
        }
        match stop.recv_timeout(poll) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
