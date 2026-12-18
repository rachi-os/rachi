//! The state the bus interface, the timer and the library API share: one store and one clock.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rachi_notify_core::{
    CloseReason, Closed, Incoming, Notification, NotificationId, NotificationStore, StoreError,
};

use crate::change::{Change, Listener};
use crate::clock::Clock;

pub struct Shared {
    store: Mutex<NotificationStore>,
    wake: Condvar,
    listeners: Mutex<Vec<Listener>>,
    clock: Arc<dyn Clock>,
    stopped: AtomicBool,
}

/// The longest the timer sleeps without looking again.
const LONGEST_SLEEP: Duration = Duration::from_secs(3600);

impl Shared {
    pub fn new(store: NotificationStore, clock: Arc<dyn Clock>) -> Arc<Self> {
        Arc::new(Self {
            store: Mutex::new(store),
            wake: Condvar::new(),
            listeners: Mutex::new(Vec::new()),
            clock,
            stopped: AtomicBool::new(false),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, NotificationStore> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `change` on the store and tells the timer, which may have a new deadline to wait for.
    /// Nobody is told of what it changes: the named methods below announce theirs.
    pub fn with_store<Output>(
        &self,
        change: impl FnOnce(&mut NotificationStore) -> Output,
    ) -> Output {
        let output = change(&mut self.lock());
        self.wake.notify_all();
        output
    }

    pub fn on_change(&self, listener: Listener) {
        self.listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(listener);
    }

    /// Changes the store with `change`, which says what happened, announces that to the listeners
    /// before the store is unlocked (so the order of the announcements is the order of the
    /// changes), and wakes the timer.
    fn announcing<Output>(
        &self,
        change: impl FnOnce(&mut NotificationStore) -> Result<(Output, Vec<Change>), StoreError>,
    ) -> Result<Output, StoreError> {
        let mut store = self.lock();
        let (output, changes) = change(&mut store)?;
        {
            let listeners = self
                .listeners
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for change in &changes {
                for listener in listeners.iter() {
                    listener(change);
                }
            }
        }
        drop(store);
        self.wake.notify_all();
        Ok(output)
    }

    pub fn notify(&self, incoming: Incoming) -> Result<NotificationId, StoreError> {
        let now = self.clock.now();
        self.announcing(|store| {
            let posted = store.notify(incoming, now)?;
            let entry = store
                .active()
                .find(|entry| entry.notification.id == posted.id)
                .cloned();
            let changes = entry
                .map(|entry| Change::Posted {
                    entry,
                    replaced: posted.replaced,
                    toast: posted.toast,
                })
                .into_iter()
                .collect();
            Ok((posted.id, changes))
        })
    }

    /// `None` when the notification is not active.
    pub fn close(
        &self,
        id: NotificationId,
        reason: CloseReason,
    ) -> Result<Option<Closed>, StoreError> {
        let now = self.clock.now();
        self.announcing(|store| {
            let closed = store.close(id, reason, now)?;
            Ok((closed, closed.map(Change::Closed).into_iter().collect()))
        })
    }

    pub fn expire_due(&self) -> Result<Vec<Closed>, StoreError> {
        let now = self.clock.now();
        self.announcing(|store| {
            let closed = store.expire_due(now)?;
            let changes = closed.iter().copied().map(Change::Closed).collect();
            Ok((closed, changes))
        })
    }

    /// `false` when it already was so: nothing is announced then.
    pub fn set_dnd(&self, on: bool) -> Result<bool, StoreError> {
        self.announcing(|store| {
            if store.dnd() == on {
                return Ok((false, Vec::new()));
            }
            store.set_dnd(on)?;
            Ok((true, vec![Change::DndChanged { on }]))
        })
    }

    /// How many closed entries were forgotten.
    pub fn clear_history(&self) -> Result<usize, StoreError> {
        self.announcing(|store| {
            let before = store.history().len();
            store.clear_history()?;
            let removed = before - store.history().len();
            Ok((removed, vec![Change::HistoryCleared { removed }]))
        })
    }

    /// `false` when `id` is active or not in the history: nothing is announced then.
    pub fn forget(&self, id: NotificationId) -> Result<bool, StoreError> {
        self.announcing(|store| {
            let forgotten = store.forget(id)?;
            let changes = if forgotten {
                vec![Change::Forgotten { id }]
            } else {
                Vec::new()
            };
            Ok((forgotten, changes))
        })
    }

    pub fn active(&self, id: NotificationId) -> Option<Notification> {
        self.lock()
            .active()
            .find(|entry| entry.notification.id == id)
            .map(|entry| entry.notification.clone())
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.wake.notify_all();
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Sleeps until the next deadline, a change of the store or `stop`.
    pub fn sleep_until_due(&self) {
        let guard = self.lock();
        if self.is_stopped() {
            return;
        }
        let wait = match guard.next_deadline() {
            Some(deadline) => Duration::from_millis(deadline.saturating_sub(self.clock.now())),
            None => LONGEST_SLEEP,
        };
        if !wait.is_zero() {
            let _ = self
                .wake
                .wait_timeout(guard, wait.min(LONGEST_SLEEP))
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}
