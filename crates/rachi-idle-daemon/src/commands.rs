use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Instant;

use rachi_idle_core::{Event, LockReason};

use crate::message::{Mailbox, Message, Report};

/// A program and its arguments.
pub type Line = Vec<OsString>;

/// The programs the actions run, found on `PATH`.
#[derive(Clone, Debug)]
pub struct Commands {
    pub lock: Line,
    pub screens_off: Line,
    pub screens_on: Line,
}

fn line(words: &[&str]) -> Line {
    words.iter().map(OsString::from).collect()
}

impl Default for Commands {
    /// `rachi lock` returns only once the session is locked (22.2). The compositor has no
    /// action for the screens in `rachi-wm`, so they go through the command of niri.
    fn default() -> Self {
        Self {
            lock: line(&["rachi", "lock"]),
            screens_off: line(&["niri", "msg", "action", "power-off-monitors"]),
            screens_on: line(&["niri", "msg", "action", "power-on-monitors"]),
        }
    }
}

fn run(words: &Line) -> bool {
    let Some((program, arguments)) = words.split_first() else {
        return false;
    };
    match Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .status()
    {
        Ok(status) if status.success() => true,
        Ok(status) => {
            Report::say(&format!("{} failed: {status}", program.to_string_lossy()));
            false
        }
        Err(cause) => {
            Report::say(&format!(
                "{} did not start: {cause}",
                program.to_string_lossy()
            ));
            false
        }
    }
}

/// Runs the lock in a thread, says in the journal how long it took, and posts how it ended. The line
/// of a lock before sleep is what tells afterwards that the session was locked before the kernel slept.
pub fn spawn_lock(words: Line, reason: LockReason, mailbox: Mailbox) {
    thread::spawn(move || {
        let started = Instant::now();
        let succeeded = run(&words);
        let cause = match reason {
            LockReason::Idle => "on idle",
            LockReason::Requested => "asked by logind",
            LockReason::Sleep => "before sleep",
        };
        let outcome = if succeeded { "locked" } else { "failed" };
        Report::say(&format!(
            "the lock {cause} {outcome} after {} ms",
            started.elapsed().as_millis()
        ));
        let _ = mailbox.send(Message::Event(Event::LockFinished { succeeded }));
    });
}

/// Runs the commands that switch the screens one after another, so that "off" never overtakes "on".
pub fn screen_worker() -> Sender<Line> {
    let (sender, receiver) = mpsc::channel::<Line>();
    thread::spawn(move || {
        for words in receiver {
            run(&words);
        }
    });
    sender
}
