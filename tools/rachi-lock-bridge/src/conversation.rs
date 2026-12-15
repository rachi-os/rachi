//! The talk with the QML: lines in, answers out, and the pause told to the QML as it begins, on
//! start, and as it ends.

use std::io::Write;
use std::time::Duration;

use rachi_lock_core::lines::{Answer, Request};

use crate::clock::Clock;
use crate::guard::{Checker, Guard, Outcome};
use crate::store::Store;

/// How often a running pause is looked at again, so that a pause that ended while the machine slept
/// is told within a second.
pub const LOOK_AGAIN: Duration = Duration::from_secs(1);

pub enum Event {
    Line(String),
    /// The wait given to [`Source::next`] ran out.
    Waited,
    /// The pipe closed: the QML is gone.
    Closed,
}

pub trait Source {
    /// The next line, or `Waited` after `wait` (`None` waits for ever).
    fn next(&mut self, wait: Option<Duration>) -> Event;
}

/// Answers the QML until it closes the pipe or says unlocked (`true`). `locked` receives the
/// compositor's confirmation. A line that is none of the requests is ignored.
pub fn converse<Time: Clock, Disk: Store, Child: Checker>(
    source: &mut impl Source,
    output: &mut impl Write,
    guard: &mut Guard<Time, Disk, Child>,
    mut locked: impl FnMut(bool),
) -> bool {
    let mut told = false;
    if let Some(left) = guard.pause_left() {
        told = true;
        if !send(Answer::Paused(seconds_up(left)), output) {
            return false;
        }
    }
    loop {
        let wait = guard.pause_left().map(|left| left.min(LOOK_AGAIN));
        let event = source.next(wait);
        if told && guard.pause_left().is_none() {
            told = false;
            if !send(Answer::Resumed, output) {
                return false;
            }
        }
        let line = match event {
            Event::Closed => return false,
            Event::Waited => continue,
            Event::Line(line) => line,
        };
        let answers = match Request::parse(&line) {
            Some(Request::Locked) => {
                locked(true);
                Vec::new()
            }
            Some(Request::Unlocked) => {
                locked(false);
                return true;
            }
            Some(Request::Check(password)) => match guard.attempt(password.as_bytes()) {
                Outcome::Granted => vec![Answer::Granted],
                Outcome::Denied { pause: None } => vec![Answer::Denied],
                Outcome::Denied { pause: Some(left) } => {
                    vec![Answer::Denied, Answer::Paused(seconds_up(left))]
                }
                Outcome::Refused { left } => vec![Answer::Paused(seconds_up(left))],
            },
            None => Vec::new(),
        };
        for answer in answers {
            told |= matches!(answer, Answer::Paused(_));
            if !send(answer, output) {
                return false;
            }
        }
    }
}

fn send(answer: Answer, output: &mut impl Write) -> bool {
    output.write_all(answer.line().as_bytes()).is_ok() && output.flush().is_ok()
}

fn seconds_up(left: Duration) -> u64 {
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

#[cfg(test)]
mod tests;
