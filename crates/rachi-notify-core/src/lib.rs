//! Notifications without a bus: the model, the active list, the bounded history and do-not-disturb.
//!
//! `rachi-notifyd` (T22, T23) speaks `org.freedesktop.Notifications` and the `notify.*` topics and
//! keeps one [`NotificationStore`]; this crate has no D-Bus, no async runtime and no clock of its own:
//! every call that depends on time takes `now` in milliseconds.

mod model;
mod persist;
mod store;

pub use model::{
    Action, CloseReason, Closed, ClosedAt, DEFAULT_TIMEOUT_MS, Entry, Expire, Hint, Hints,
    Incoming, Notification, NotificationId, PROGRESS_DONE, Posted, Timestamp, Urgency, VALUE_HINT,
};
pub use store::{DEFAULT_HISTORY_BOUND, NotificationStore, StoreError, WRITE_DELAY_MS};
