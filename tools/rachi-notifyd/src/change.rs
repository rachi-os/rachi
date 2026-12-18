//! What a change of the store looks like to a listener: one value per kind of change.

use rachi_notify_core::{Closed, Entry};

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// A new notification, or one replaced in place.
    Posted {
        entry: Entry,
        replaced: bool,
        /// False while do-not-disturb holds it.
        toast: bool,
    },
    /// Expired, dismissed, closed by a call.
    Closed(Closed),
    DndChanged {
        on: bool,
    },
    /// The closed entries were forgotten.
    HistoryCleared {
        removed: usize,
    },
    /// One closed entry was forgotten.
    Forgotten {
        id: u32,
    },
}

/// Called for every change, in the order the changes happen, while the store is still locked: a
/// listener must not touch the store (or it waits for itself), only pass the change on.
pub type Listener = Box<dyn Fn(&Change) + Send + Sync>;
