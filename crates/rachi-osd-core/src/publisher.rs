//! The limiter with a clock and somewhere to send to.

use std::time::{Duration, Instant};

use crate::event::OsdEvent;
use crate::limiter::{Limiter, Limits};

/// Monotonic time from any fixed origin; a test hands in its own.
pub trait Clock {
    fn now(&self) -> Duration;
}

/// The clock of the machine: the time since it was made.
pub struct SystemClock(Instant);

impl SystemClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

/// Where the events that passed the limit go.
pub trait Sink {
    fn send(&mut self, event: &OsdEvent);
}

/// Publishes events at the rate 01.6 allows. A caller that held something calls [`flush`] when
/// [`next_due`] says, so the last value of a burst is never lost.
///
/// [`flush`]: OsdPublisher::flush
/// [`next_due`]: OsdPublisher::next_due
pub struct OsdPublisher<TheClock: Clock, TheSink: Sink> {
    clock: TheClock,
    sink: TheSink,
    limiter: Limiter,
}

impl<TheClock: Clock, TheSink: Sink> OsdPublisher<TheClock, TheSink> {
    pub fn new(clock: TheClock, sink: TheSink, limits: Limits) -> Self {
        Self {
            clock,
            sink,
            limiter: Limiter::new(limits),
        }
    }

    pub fn publish(&mut self, event: OsdEvent) {
        if let Some(event) = self.limiter.offer(event, self.clock.now()) {
            self.sink.send(&event);
        }
    }

    /// Sends the held events whose window has ended.
    pub fn flush(&mut self) {
        for event in self.limiter.due(self.clock.now()) {
            self.sink.send(&event);
        }
    }

    /// How long until [`flush`](Self::flush) has something to send; `None` when nothing is held.
    pub fn next_due(&self) -> Option<Duration> {
        self.limiter.next_due(self.clock.now())
    }
}
