//! What the actions of the idle machine touch.

use std::sync::mpsc::Sender;

use rachi_idle_core::{Action, LockReason, Schedule};
use zbus::Connection;

use crate::commands::{Commands, Line, screen_worker, spawn_lock};
use crate::logind::Logind;
use crate::message::{Mailbox, Message, Report};
use rachi_idle_core::Event;

/// Where the idle times are watched: the compositor in the daemon, a fake in tests.
pub trait Arm: Send {
    fn arm(&self, schedule: &Schedule);
}

pub struct System {
    idle: Box<dyn Arm>,
    logind: Logind,
    commands: Commands,
    screens: Sender<Line>,
    mailbox: Mailbox,
}

impl System {
    pub fn new(idle: Box<dyn Arm>, bus: Connection, commands: Commands, mailbox: Mailbox) -> Self {
        Self {
            idle,
            logind: Logind::new(bus),
            commands,
            screens: screen_worker(),
            mailbox,
        }
    }

    pub fn perform(&mut self, action: Action) {
        match action {
            Action::Arm(schedule) => self.idle.arm(&schedule),
            Action::RunLock(reason) => {
                spawn_lock(self.commands.lock.clone(), reason, self.mailbox.clone());
            }
            Action::LockFailed(reason) => Report::say(match reason {
                LockReason::Sleep => {
                    "the lock before sleep failed: releasing the inhibitor, the session may sleep unlocked"
                }
                LockReason::Idle => "the lock on idle failed",
                LockReason::Requested => "the lock asked by logind failed",
            }),
            Action::ScreensOff => {
                let _ = self.screens.send(self.commands.screens_off.clone());
            }
            Action::ScreensOn => {
                let _ = self.screens.send(self.commands.screens_on.clone());
            }
            Action::Suspend => self.logind.suspend(),
            Action::TakeInhibitor => {
                if !self.logind.take_inhibitor() {
                    let _ = self.mailbox.send(Message::Event(Event::InhibitorRefused));
                }
            }
            Action::ReleaseInhibitor => self.logind.release_inhibitor(),
            Action::SleptBeforeLocked => Report::say(
                "the machine slept before the lock was confirmed: logind waited no longer \
                 (InhibitDelayMaxSec); the lock is still being taken",
            ),
        }
    }
}
