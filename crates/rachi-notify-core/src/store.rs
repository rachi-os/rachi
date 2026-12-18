//! The store: active list, bounded history and do-not-disturb in one persisted list.

use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::model::{
    CloseReason, Closed, ClosedAt, Entry, Incoming, Notification, NotificationId, Posted,
    Timestamp, Urgency,
};
use crate::persist::{self, LoadError, SCHEMA_VERSION, Snapshot};

/// Entries kept, active and closed together. A notification is under a kilobyte, so the file stays
/// near 200 KB, which is cheap to rewrite whole on every change, and it holds weeks of ordinary use.
pub const DEFAULT_HISTORY_BOUND: usize = 200;

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    /// The file is not what this code wrote; it is left untouched.
    Corrupt(String),
    /// `schemaVersion` is newer than this code reads; the file is never overwritten.
    Newer(u32),
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "notification history: {error}"),
            Self::Corrupt(reason) => write!(formatter, "notification history is corrupt: {reason}"),
            Self::Newer(version) => {
                write!(
                    formatter,
                    "notification history has schemaVersion {version}, newer than supported"
                )
            }
        }
    }
}

impl std::error::Error for StoreError {}

impl From<LoadError> for StoreError {
    fn from(error: LoadError) -> Self {
        match error {
            LoadError::Io(error) => Self::Io(error),
            LoadError::Corrupt(reason) => Self::Corrupt(reason),
            LoadError::Newer(version) => Self::Newer(version),
        }
    }
}

/// Entries are in arrival order; a replacement keeps its place. Every change is written to the file
/// before the call returns.
#[derive(Debug)]
pub struct NotificationStore {
    path: PathBuf,
    bound: usize,
    next_id: NotificationId,
    dnd: bool,
    entries: Vec<Entry>,
}

impl NotificationStore {
    /// Loads `path` if it exists. Notifications still active in the file stay active (the daemon
    /// restarted, the senders did not). `bound` below 1 is taken as 1.
    pub fn open(path: impl Into<PathBuf>, bound: usize) -> Result<Self, StoreError> {
        let path = path.into();
        let mut store = Self {
            path,
            bound: bound.max(1),
            next_id: 1,
            dnd: false,
            entries: Vec::new(),
        };
        if let Some(snapshot) = persist::load(&store.path)? {
            store.next_id = snapshot.next_id.max(1);
            store.dnd = snapshot.dnd;
            store.entries = snapshot.entries;
        }
        Ok(store)
    }

    pub fn notify(&mut self, incoming: Incoming, now: Timestamp) -> Result<Posted, StoreError> {
        let replace_at = incoming.replaces_id.and_then(|id| self.active_position(id));
        let id = match replace_at {
            Some(position) => self.entries[position].notification.id,
            None => self.take_id(),
        };
        let incoming_urgency = incoming.urgency;
        let entry = Entry {
            notification: Notification {
                id,
                app: incoming.app,
                summary: incoming.summary,
                body: incoming.body,
                urgency: incoming.urgency,
                actions: incoming.actions,
                expire: incoming.expire,
                hints: incoming.hints,
                shown_at: now,
            },
            held: self.dnd && incoming_urgency != Urgency::Critical,
            closed: None,
        };
        let toast = !entry.held;
        match replace_at {
            Some(position) => self.entries[position] = entry,
            None => {
                self.entries.push(entry);
                self.trim();
            }
        }
        self.save()?;
        Ok(Posted {
            id,
            replaced: replace_at.is_some(),
            toast,
        })
    }

    /// `None` when `id` is not active (already closed or never existed).
    pub fn close(
        &mut self,
        id: NotificationId,
        reason: CloseReason,
        now: Timestamp,
    ) -> Result<Option<Closed>, StoreError> {
        let Some(position) = self.active_position(id) else {
            return Ok(None);
        };
        self.entries[position].closed = Some(ClosedAt { reason, at: now });
        self.save()?;
        Ok(Some(Closed { id, reason }))
    }

    /// Closes everything whose deadline is not after `now`, with reason `Expired`.
    pub fn expire_due(&mut self, now: Timestamp) -> Result<Vec<Closed>, StoreError> {
        let mut closed = Vec::new();
        for entry in self
            .entries
            .iter_mut()
            .filter(|entry| entry.closed.is_none())
        {
            if entry
                .notification
                .deadline()
                .is_some_and(|deadline| deadline <= now)
            {
                entry.closed = Some(ClosedAt {
                    reason: CloseReason::Expired,
                    at: now,
                });
                closed.push(Closed {
                    id: entry.notification.id,
                    reason: CloseReason::Expired,
                });
            }
        }
        if !closed.is_empty() {
            self.save()?;
        }
        Ok(closed)
    }

    /// The earliest deadline among the active ones: when the daemon should wake up next.
    pub fn next_deadline(&self) -> Option<Timestamp> {
        self.active()
            .filter_map(|entry| entry.notification.deadline())
            .min()
    }

    pub fn active(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| entry.closed.is_none())
    }

    /// Active and not held by do-not-disturb: what the shell may draw as popups.
    pub fn toasts(&self) -> impl Iterator<Item = &Entry> {
        self.active().filter(|entry| !entry.held)
    }

    /// Every entry, oldest first, active ones included.
    pub fn history(&self) -> &[Entry] {
        &self.entries
    }

    /// Forgets the closed entries; the active ones stay.
    pub fn clear_history(&mut self) -> Result<(), StoreError> {
        self.entries.retain(|entry| entry.closed.is_none());
        self.save()
    }

    /// Forgets one closed entry; `false` when `id` is active or not in the history.
    pub fn forget(&mut self, id: NotificationId) -> Result<bool, StoreError> {
        let Some(position) = self
            .entries
            .iter()
            .position(|entry| entry.closed.is_some() && entry.notification.id == id)
        else {
            return Ok(false);
        };
        self.entries.remove(position);
        self.save()?;
        Ok(true)
    }

    pub fn dnd(&self) -> bool {
        self.dnd
    }

    /// Affects what arrives afterwards; what was held stays held.
    pub fn set_dnd(&mut self, on: bool) -> Result<(), StoreError> {
        self.dnd = on;
        self.save()
    }

    fn active_position(&self, id: NotificationId) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.closed.is_none() && entry.notification.id == id)
    }

    fn take_id(&mut self) -> NotificationId {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or(1);
        id
    }

    /// Over the bound the oldest closed entry goes first; only when all are active the oldest one.
    fn trim(&mut self) {
        while self.entries.len() > self.bound {
            let victim = self
                .entries
                .iter()
                .position(|entry| entry.closed.is_some())
                .unwrap_or(0);
            self.entries.remove(victim);
        }
    }

    fn save(&self) -> Result<(), StoreError> {
        let snapshot = Snapshot {
            schema_version: SCHEMA_VERSION,
            next_id: self.next_id,
            dnd: self.dnd,
            entries: self.entries.clone(),
        };
        persist::save(&self.path, &snapshot).map_err(StoreError::Io)
    }
}
