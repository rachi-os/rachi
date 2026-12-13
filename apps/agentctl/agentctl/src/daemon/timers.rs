//! The timer of the daemon: collects limits and ticks the auto-switch loop on the intervals
//! of the policy.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::shared::Daemon;

/// How often the timer looks at the clock. The policy's intervals are checked against it, so
/// a changed interval takes effect within a poll.
pub const POLL: Duration = Duration::from_secs(2);

/// How often a locked daemon asks the key source again: every ask is a call to the keyring.
pub const LOCKED_RETRY: Duration = Duration::from_secs(30);

/// The clock of the timer: how often it looks, and how long a locked daemon waits between asks.
#[derive(Clone, Copy)]
pub struct Pace {
    pub poll: Duration,
    pub locked_retry: Duration,
}

impl Pace {
    /// What the daemon runs with.
    pub const REAL: Pace = Pace {
        poll: POLL,
        locked_retry: LOCKED_RETRY,
    };

    /// A pace that retries a locked key at every poll: for tests.
    #[cfg(test)]
    pub const fn every(poll: Duration) -> Pace {
        Pace {
            poll,
            locked_retry: poll,
        }
    }
}

/// Runs until `stop` gets a message or is dropped. Both passes first run after one poll, so
/// a daemon that has just started (and may just have been unlocked) is not hit at once.
///
/// The passes take the service's lock for their whole length, network calls included: the
/// service makes those calls inside its methods, so the lock cannot be let go meanwhile.
pub fn run(daemon: &Daemon, stop: &Receiver<()>, pace: Pace) {
    let poll = pace.poll;
    let mut collect_due = Instant::now() + poll;
    let mut tick_due = collect_due;
    loop {
        let now = Instant::now();
        let (collect_every, tick_every) = daemon.intervals();
        if now >= collect_due {
            // Locked: ask the key source again soon, not minutes later, but not at every poll.
            collect_due = now
                + if daemon.collect_pass() {
                    collect_every
                } else {
                    pace.locked_retry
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
