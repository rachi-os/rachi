//! The rate rule of 01.6: "частота ограничена и одинаковые значения склеиваются" (the stream is
//! limited in rate and identical values are merged; level streams up to 30 Hz).
//!
//! Per kind: at most [`Limits::per_second`] events a second; an event inside the window of the last
//! one sent is held and the latest held one replaces it, so the newest value is always the one
//! that arrives, when the window ends; a value equal to the last one sent is dropped. Time comes
//! in as a `Duration` from any fixed origin.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::event::{Kind, OsdEvent};

/// The rate for level streams in 01.6.
pub const DEFAULT_PER_SECOND: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub per_second: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            per_second: DEFAULT_PER_SECOND,
        }
    }
}

impl Limits {
    /// The time between two events of one kind.
    pub fn window(self) -> Duration {
        Duration::from_secs(1) / self.per_second.max(1)
    }
}

struct Slot {
    sent_at: Duration,
    sent: OsdEvent,
    held: Option<OsdEvent>,
}

pub struct Limiter {
    window: Duration,
    slots: BTreeMap<Kind, Slot>,
}

impl Limiter {
    pub fn new(limits: Limits) -> Self {
        Self {
            window: limits.window(),
            slots: BTreeMap::new(),
        }
    }

    /// The event to send now, if there is one; otherwise it is held or dropped.
    pub fn offer(&mut self, event: OsdEvent, now: Duration) -> Option<OsdEvent> {
        let kind = event.kind();
        let Some(slot) = self.slots.get_mut(&kind) else {
            self.slots.insert(kind, Slot::sent_now(&event, now));
            return Some(event);
        };
        if slot.sent == event {
            slot.held = None;
            return None;
        }
        if now.saturating_sub(slot.sent_at) >= self.window {
            *slot = Slot::sent_now(&event, now);
            return Some(event);
        }
        slot.held = Some(event);
        None
    }

    /// The held events whose window has ended, to send now.
    pub fn due(&mut self, now: Duration) -> Vec<OsdEvent> {
        let window = self.window;
        let mut due = Vec::new();
        for slot in self.slots.values_mut() {
            if now.saturating_sub(slot.sent_at) >= window
                && let Some(event) = slot.held.take()
            {
                *slot = Slot::sent_now(&event, now);
                due.push(event);
            }
        }
        due
    }

    /// How long until the first held event is due; `None` when nothing is held.
    pub fn next_due(&self, now: Duration) -> Option<Duration> {
        self.slots
            .values()
            .filter(|slot| slot.held.is_some())
            .map(|slot| (slot.sent_at + self.window).saturating_sub(now))
            .min()
    }
}

impl Slot {
    fn sent_now(event: &OsdEvent, now: Duration) -> Self {
        Self {
            sent_at: now,
            sent: event.clone(),
            held: None,
        }
    }
}
