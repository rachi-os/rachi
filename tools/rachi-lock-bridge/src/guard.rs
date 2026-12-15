//! One password attempt, with the growing pause around it (22.2).
//!
//! The order is the point. A wrong password is counted and the record written BEFORE the password
//! goes to the checking child, and a right answer clears it, so a crash at any moment in between
//! (of the child, of the bridge, of the whole lock) leaves the attempt counted and gives no free
//! try. During a pause the child is not asked and nothing is counted. An empty password is asked
//! but never counted: it guesses nothing.

use std::time::Duration;

use rachi_lock_core::ladder::Ladder;
use rachi_lock_core::record;

use crate::clock::Clock;
use crate::store::{Loaded, Store};

/// The checking child as the guard uses it.
pub trait Checker {
    /// `false` when no child could be started: then no password has been seen by anyone.
    fn ready(&mut self) -> bool;
    /// `true` only when the child said yes; a child that dies on the way says no.
    fn ask(&mut self, password: &[u8]) -> bool;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Granted,
    /// Wrong, or the child could not be asked. `pause` is set when this answer began a pause.
    Denied {
        pause: Option<Duration>,
    },
    /// Input is closed for `left` more; the password was not looked at and nothing was counted.
    Refused {
        left: Duration,
    },
}

pub struct Guard<Time, Disk, Child> {
    clock: Time,
    store: Disk,
    checker: Child,
    ladder: Ladder,
}

impl<Time: Clock, Disk: Store, Child: Checker> Guard<Time, Disk, Child> {
    /// Takes up the record of an earlier run. No record is a clean start. A record that is there
    /// and cannot be read or understood is [`Ladder::distrusted`]: it opens nothing (a password is
    /// still needed), gives no free tries, and ends by itself after the first pause, so it can
    /// never lock the user out for good. The record is then rewritten, so the pause survives too.
    pub fn open(clock: Time, mut store: Disk, checker: Child) -> Self {
        let now = clock.now();
        let ladder = match store.load() {
            Loaded::Missing => Ladder::new(),
            Loaded::Found(bytes) => record::parse(&bytes, now).unwrap_or_else(|| {
                eprintln!("rachi-lock-bridge: the attempt record is damaged; pausing as for a first lockout");
                Ladder::distrusted(now)
            }),
            Loaded::Unreadable => {
                eprintln!("rachi-lock-bridge: the attempt record cannot be read; pausing as for a first lockout");
                Ladder::distrusted(now)
            }
        };
        let mut guard = Self {
            clock,
            store,
            checker,
            ladder,
        };
        if guard.ladder != Ladder::new() {
            guard.persist();
        }
        guard
    }

    /// How long input stays closed, if it does.
    pub fn pause_left(&self) -> Option<Duration> {
        self.ladder.remaining(self.clock.now())
    }

    pub fn attempt(&mut self, password: &[u8]) -> Outcome {
        let now = self.clock.now();
        if let Some(left) = self.ladder.remaining(now) {
            return Outcome::Refused { left };
        }
        if !self.checker.ready() {
            return Outcome::Denied { pause: None };
        }
        // An Enter in an empty field guesses nothing (owner, 2026-12-15): it is asked, because it
        // is the password of a user who has none (`nullok`), but it is not counted.
        if password.is_empty() {
            return if self.checker.ask(password) {
                self.ladder.clear();
                self.persist();
                Outcome::Granted
            } else {
                Outcome::Denied { pause: None }
            };
        }
        let pause = self.ladder.count_wrong(now);
        self.persist();
        if self.checker.ask(password) {
            self.ladder.clear();
            self.persist();
            Outcome::Granted
        } else {
            Outcome::Denied { pause }
        }
    }

    /// A record that cannot be written is logged (no count in the line) and the count goes on in
    /// memory: the pause still holds for this run.
    fn persist(&mut self) {
        let text = record::render(&self.ladder);
        if let Err(cause) = self.store.save(&text) {
            eprintln!(
                "rachi-lock-bridge: the attempt record could not be written ({}); counting in memory",
                cause.kind()
            );
        }
    }
}

#[cfg(test)]
mod tests;
