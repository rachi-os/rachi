//! The cases every implementation of [`ShellHost`] must pass.
//!
//! A case never calls a shell by name: the [`Fixture`] plays the daemons
//! (`rachi-notifyd`, the audio and display services, `rachi-wmd`) and reads
//! back what the shell shows, so the same cases run on the shell in memory
//! and, later, on the real one.
//!
//! Group 1 (`display`, `desktop`): what the shell shows and where it takes it from.
//! Group `none`: the empty state, where no implementation of the kind is enabled (05.1).

mod desktop;
mod display;
mod none;

pub use none::{NONE_CASES, NoneCase, NoneFixture, run_all_none};

use rachi_caps::Cap;
use serde_json::Value;

use crate::host::{Result, ShellHost};
use crate::model::{Desktop, Notification, OsdEvent};
use crate::route::Routed;

pub trait Fixture {
    fn host(&self) -> &dyn ShellHost;

    /// A daemon publishes `payload` on `topic`; what the shell makes of it is returned.
    fn publish(&self, topic: &str, payload: &Value) -> Result<Routed>;

    /// The notification daemon takes a notification into its history and
    /// publishes it on `notify.event`.
    fn daemon_notify(&self, notification: &Notification);

    /// The notification daemon's history, which a shell never owns.
    fn daemon_history(&self) -> Vec<Notification>;

    /// The shell process dies and starts again; on subscribing it gets the
    /// daemon's state first (ADR-0033, rule 5).
    fn restart_host(&self);

    fn shown_notifications(&self) -> Vec<Notification>;

    /// Every indicator shown since the shell started, in order.
    fn shown_osd(&self) -> Vec<OsdEvent>;

    fn desktop(&self) -> Desktop;

    /// Whether the shell is expected to declare `cap`; the cases take the
    /// branch of a capability from here.
    fn has(&self, cap: Cap) -> bool {
        self.host().caps().has(cap)
    }
}

pub type Case = fn(&dyn Fixture);

/// Every case by its name, in the order `run_all` runs them.
pub const CASES: &[(&str, Case)] = &[
    (
        "notifications_are_shown_not_owned",
        display::notifications_are_shown_not_owned,
    ),
    ("osd_follows_ipc_topics", display::osd_follows_ipc_topics),
    (
        "desktop_data_only_from_wm_topics",
        desktop::desktop_data_only_from_wm_topics,
    ),
];

/// Runs every case against the fixture.
///
/// # Panics
/// When a case does not hold.
pub fn run_all(fixture: &dyn Fixture) {
    for (_, case) in CASES {
        case(fixture);
    }
}
