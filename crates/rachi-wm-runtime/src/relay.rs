//! Keeping the daemon alive across the loss of its compositor.
//!
//! Two loops, both on threads of their own:
//!
//! - [`relay_events`] hands the events of the compositor on and, when the
//!   stream ends (the bridge died; its next call starts it again), asks for
//!   a new stream after a growing pause. A bridge that lives keeps its own
//!   link to niri and re-opens it every 500 ms, so a niri that restarts
//!   needs nothing from here.
//! - [`watch_presence`] reads the compositor now and then; one that has not
//!   answered for [`Timing::gone_after`] is gone for good: the session has
//!   ended and the daemon stops.

use std::thread;
use std::time::{Duration, Instant};

use rachi_wm::{EventStream, WmEvent};

/// The pauses and bounds of both loops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// The first pause before a stream is asked for again; it doubles.
    pub retry_first: Duration,
    /// The pause never grows past this.
    pub retry_max: Duration,
    /// How often the compositor is read to see that it is there.
    pub probe_every: Duration,
    /// A compositor that has answered nothing for this long is gone for good.
    pub gone_after: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            retry_first: Duration::from_millis(100),
            retry_max: Duration::from_secs(2),
            probe_every: Duration::from_secs(2),
            gone_after: Duration::from_secs(30),
        }
    }
}

impl Timing {
    /// The default, with another bound for "gone for good"; the probe is
    /// made often enough to see it.
    pub fn gone_after(bound: Duration) -> Self {
        let default = Self::default();
        Self {
            gone_after: bound,
            probe_every: default.probe_every.min(bound / 4),
            ..default
        }
    }
}

/// Sends every event of `stream`, then of the streams `reopen` gives after
/// it, to `publish`; returns when `publish` says `false`.
pub fn relay_events(
    mut stream: EventStream,
    reopen: impl Fn() -> rachi_wm::Result<EventStream>,
    publish: impl Fn(WmEvent) -> bool,
    timing: Timing,
) {
    loop {
        for event in stream.flatten() {
            if !publish(event) {
                return;
            }
        }
        let mut pause = timing.retry_first;
        stream = loop {
            thread::sleep(pause);
            match reopen() {
                Ok(next) => break next,
                Err(_) => pause = (pause * 2).min(timing.retry_max),
            }
        };
    }
}

/// Calls `on_gone` once, and returns, when `present` has said `false`
/// continuously for [`Timing::gone_after`].
pub fn watch_presence(present: impl Fn() -> bool, on_gone: impl FnOnce(), timing: Timing) {
    let mut absent_since: Option<Instant> = None;
    loop {
        thread::sleep(timing.probe_every);
        if present() {
            absent_since = None;
            continue;
        }
        let since = *absent_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= timing.gone_after {
            on_gone();
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use rachi_agent::AgentError;
    use rachi_wm::WindowId;

    use super::*;

    const QUICK: Timing = Timing {
        retry_first: Duration::from_millis(5),
        retry_max: Duration::from_millis(20),
        probe_every: Duration::from_millis(10),
        gone_after: Duration::from_millis(80),
    };

    fn closed(id: u64) -> WmEvent {
        WmEvent::WindowClosed { id: WindowId(id) }
    }

    fn stream_of(events: Vec<WmEvent>) -> EventStream {
        Box::new(events.into_iter().map(Ok))
    }

    #[test]
    fn an_ended_stream_is_asked_for_again_with_pauses_between_failures() {
        let attempts = AtomicUsize::new(0);
        let heard = Mutex::new(Vec::new());
        relay_events(
            stream_of(vec![closed(1)]),
            || match attempts.fetch_add(1, Ordering::SeqCst) {
                0 | 1 => Err(AgentError::internal("the bridge is down")),
                _ => Ok(stream_of(vec![closed(2)])),
            },
            |event| {
                heard.lock().unwrap().push(event);
                heard.lock().unwrap().len() < 2
            },
            QUICK,
        );
        assert_eq!(*heard.lock().unwrap(), [closed(1), closed(2)]);
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_compositor_that_stays_absent_is_gone_after_the_bound_and_a_return_resets_it() {
        let reads = AtomicUsize::new(0);
        let gone = AtomicUsize::new(0);
        let started = Instant::now();
        watch_presence(
            || {
                let read = reads.fetch_add(1, Ordering::SeqCst);
                read == 3
            },
            || {
                gone.fetch_add(1, Ordering::SeqCst);
            },
            QUICK,
        );
        assert_eq!(gone.load(Ordering::SeqCst), 1);
        assert!(
            reads.load(Ordering::SeqCst) > 4,
            "the return at read 3 reset the clock"
        );
        assert!(started.elapsed() >= QUICK.gone_after);
    }
}
