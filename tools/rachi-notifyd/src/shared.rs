//! The state the bus interface, the timer and the library API share: one store and one clock.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rachi_notify_core::{
    CloseReason, Closed, Incoming, Notification, NotificationId, NotificationStore, StoreError,
    Timestamp,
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

fn wake_at(store: &NotificationStore) -> Option<Timestamp> {
    [store.next_deadline(), store.write_due_at()]
        .into_iter()
        .flatten()
        .min()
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

    /// Writes the progress that waits for the file, if it has waited long enough.
    pub fn flush_due(&self) -> Result<bool, StoreError> {
        let now = self.clock.now();
        self.lock().flush_due(now)
    }

    /// The timer is told to end; what waits for the file is written now.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = self.lock().flush();
        self.wake.notify_all();
    }

    /// When the timer must look again: the next expiry or the write of a waiting progress.
    #[cfg(test)]
    pub fn next_wake(&self) -> Option<Timestamp> {
        wake_at(&self.lock())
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
        let wait = match wake_at(&guard) {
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rachi_notify_core::{Expire, Hint, Hints, Incoming, Urgency, VALUE_HINT, WRITE_DELAY_MS};
    use rachi_paths::UserPaths;

    use super::*;
    use crate::clock::FakeClock;

    struct Fixture {
        shared: Arc<Shared>,
        clock: Arc<FakeClock>,
        file: PathBuf,
        _home: tempfile::TempDir,
    }

    fn fixture() -> Fixture {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().to_owned();
        let file =
            UserPaths::from_lookup(|name| (name == "HOME").then(|| root.clone().into_os_string()))
                .unwrap()
                .notify_history_file();
        let clock = Arc::new(FakeClock::default());
        let store = NotificationStore::open(&file, 10).unwrap();
        Fixture {
            shared: Shared::new(store, clock.clone()),
            clock,
            file,
            _home: home,
        }
    }

    fn step(replaces_id: Option<NotificationId>, value: i64) -> Incoming {
        let mut hints = Hints::new();
        hints.insert(VALUE_HINT.to_owned(), Hint::Int(value));
        Incoming {
            replaces_id,
            app: "copy".to_owned(),
            summary: "Copying".to_owned(),
            body: String::new(),
            urgency: Urgency::Normal,
            actions: Vec::new(),
            expire: Expire::Default,
            hints,
        }
    }

    impl Fixture {
        fn value_on_disk(&self) -> Option<u8> {
            NotificationStore::open(&self.file, 10)
                .unwrap()
                .history()
                .last()
                .and_then(|entry| entry.notification.progress())
        }
    }

    #[test]
    fn a_hundred_steps_in_a_second_are_written_once_more_by_the_timer() {
        let fixture = fixture();
        let id = fixture.shared.notify(step(None, 0)).unwrap();
        for value in 1..=99 {
            fixture.clock.advance(10);
            fixture.shared.notify(step(Some(id), value)).unwrap();
        }
        assert_eq!(fixture.value_on_disk(), Some(0));
        fixture.shared.flush_due().unwrap();
        assert_eq!(fixture.value_on_disk(), Some(0), "not yet a second");
        fixture.clock.advance(WRITE_DELAY_MS);
        fixture.shared.flush_due().unwrap();
        assert_eq!(fixture.value_on_disk(), Some(99));
    }

    #[test]
    fn a_stop_writes_what_waits_at_once() {
        let fixture = fixture();
        let id = fixture.shared.notify(step(None, 0)).unwrap();
        fixture.shared.notify(step(Some(id), 55)).unwrap();
        assert_eq!(fixture.value_on_disk(), Some(0));
        fixture.shared.stop();
        assert_eq!(fixture.value_on_disk(), Some(55));
    }

    #[test]
    fn the_timer_wakes_for_the_waiting_write() {
        let fixture = fixture();
        let id = fixture.shared.notify(step(None, 0)).unwrap();
        fixture.clock.advance(300);
        fixture.shared.notify(step(Some(id), 5)).unwrap();
        assert_eq!(
            fixture.shared.next_wake(),
            Some(300 + WRITE_DELAY_MS),
            "a progress without a time has no deadline of its own"
        );
    }
}
