//! The running daemon: the interface on a bus connection, the timer and the API for the ipc part.

use std::sync::Arc;
use std::thread::{self, JoinHandle};

use rachi_notify_core::{CloseReason, NotificationId, NotificationStore};
use zbus::connection::Builder;
use zbus::fdo;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, block_on};

use crate::change::Listener;
use crate::clock::Clock;
use crate::interface::{Notifications, announce_closed, failed};
use crate::shared::Shared;

pub const BUS_NAME: &str = "org.freedesktop.Notifications";
pub const OBJECT_PATH: &str = "/org/freedesktop/Notifications";

pub struct Daemon {
    connection: Connection,
    shared: Arc<Shared>,
    timer: Option<JoinHandle<()>>,
}

impl Daemon {
    /// Serves the interface and takes the name on the bus `builder` connects to. Tests pass a
    /// private bus; the program passes the session bus.
    pub async fn serve(
        builder: Builder<'_>,
        store: NotificationStore,
        clock: Arc<dyn Clock>,
    ) -> zbus::Result<Self> {
        let shared = Shared::new(store, clock);
        let connection = builder
            .serve_at(OBJECT_PATH, Notifications::new(Arc::clone(&shared)))
            .name(BUS_NAME)
            .build()
            .await?;
        Ok(Self {
            connection,
            shared,
            timer: None,
        })
    }

    /// Starts the thread that closes notifications when their time is up. Tests with a fake clock
    /// do not start it and call [`Daemon::tick`] after moving the clock.
    pub fn start_timer(&mut self) {
        if self.timer.is_some() {
            return;
        }
        let (shared, connection) = (Arc::clone(&self.shared), self.connection.clone());
        self.timer = Some(thread::spawn(move || {
            while !shared.is_stopped() {
                let _ = shared.flush_due();
                let _ = block_on(tick(&connection, &shared));
                shared.sleep_until_due();
            }
        }));
    }

    /// Closes what is due now and sends `NotificationClosed(id, 1)` for each.
    pub async fn tick(&self) -> fdo::Result<()> {
        tick(&self.connection, &self.shared).await
    }

    /// The user closed it in the shell: `NotificationClosed(id, 2)`. `false` when not active.
    pub async fn dismiss(&self, id: NotificationId) -> fdo::Result<bool> {
        let closed = self
            .shared
            .close(id, CloseReason::Dismissed)
            .map_err(failed)?;
        announce_closed(&self.emitter()?, closed.as_slice()).await;
        Ok(closed.is_some())
    }

    /// The user pressed a button: `ActionInvoked(id, key)`, then the notification closes as
    /// dismissed unless it carries the `resident` hint. `false` when the notification is not active
    /// or has no such action; nothing is sent then.
    pub async fn invoke_action(&self, id: NotificationId, key: &str) -> fdo::Result<bool> {
        let Some(notification) = self.shared.active(id) else {
            return Ok(false);
        };
        if !notification.actions.iter().any(|action| action.key == key) {
            return Ok(false);
        }
        let emitter = self.emitter()?;
        Notifications::action_invoked(&emitter, id, key)
            .await
            .map_err(fdo::Error::from)?;
        let resident =
            notification.hints.get("resident") == Some(&rachi_notify_core::Hint::Bool(true));
        if !resident {
            self.dismiss(id).await?;
        }
        Ok(true)
    }

    /// Calls `listener` for every change of the store from now on: a notification posted, closed
    /// (by the user, by a call, by time), do-not-disturb switched, the history cleared. See
    /// [`Listener`] for what it may do.
    pub fn on_change(&self, listener: Listener) {
        self.shared.on_change(listener);
    }

    /// `false` when do-not-disturb already was so.
    pub fn set_dnd(&self, on: bool) -> fdo::Result<bool> {
        self.shared.set_dnd(on).map_err(failed)
    }

    /// Forgets the closed entries and says how many.
    pub fn clear_history(&self) -> fdo::Result<usize> {
        self.shared.clear_history().map_err(failed)
    }

    /// Forgets one closed notification; `false` when it is active or unknown.
    pub fn forget(&self, id: NotificationId) -> fdo::Result<bool> {
        self.shared.forget(id).map_err(failed)
    }

    /// The ids of the active notifications.
    pub fn active_ids(&self) -> Vec<NotificationId> {
        self.shared
            .with_store(|store| store.active().map(|entry| entry.notification.id).collect())
    }

    /// Reads the store, or changes it in a way nobody needs to hear of (tests), and wakes the timer.
    /// What it changes is not announced to [`Daemon::on_change`]; the methods above are.
    pub fn with_store<Output>(
        &self,
        change: impl FnOnce(&mut NotificationStore) -> Output,
    ) -> Output {
        self.shared.with_store(change)
    }

    fn emitter(&self) -> fdo::Result<SignalEmitter<'static>> {
        SignalEmitter::new(&self.connection, OBJECT_PATH).map_err(fdo::Error::from)
    }
}

async fn tick(connection: &Connection, shared: &Shared) -> fdo::Result<()> {
    let closed = shared.expire_due().map_err(failed)?;
    let emitter = SignalEmitter::new(connection, OBJECT_PATH).map_err(fdo::Error::from)?;
    announce_closed(&emitter, &closed).await;
    Ok(())
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.shared.stop();
        if let Some(timer) = self.timer.take() {
            let _ = timer.join();
        }
    }
}
