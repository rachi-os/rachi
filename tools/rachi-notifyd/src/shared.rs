//! The state the bus interface, the timer and the library API share: one store and one clock.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rachi_notify_core::{
    CloseReason, Closed, Incoming, Notification, NotificationId, NotificationStore, StoreError,
};

use crate::clock::Clock;

pub struct Shared {
    store: Mutex<NotificationStore>,
    wake: Condvar,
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
            clock,
            stopped: AtomicBool::new(false),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, NotificationStore> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `change` on the store and tells the timer, which may have a new deadline to wait for.
    pub fn with_store<Output>(
        &self,
        change: impl FnOnce(&mut NotificationStore) -> Output,
    ) -> Output {
        let output = change(&mut self.lock());
        self.wake.notify_all();
        output
    }

    pub fn notify(&self, incoming: Incoming) -> Result<NotificationId, StoreError> {
        let now = self.clock.now();
        self.with_store(|store| store.notify(incoming, now))
            .map(|posted| posted.id)
    }

    /// `None` when the notification is not active.
    pub fn close(
        &self,
        id: NotificationId,
        reason: CloseReason,
    ) -> Result<Option<Closed>, StoreError> {
        let now = self.clock.now();
        self.with_store(|store| store.close(id, reason, now))
    }

    pub fn expire_due(&self) -> Result<Vec<Closed>, StoreError> {
        let now = self.clock.now();
        self.with_store(|store| store.expire_due(now))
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
