//! The service: the reads and the commands answer from the daemon, `notify.event` carries what the
//! daemon announces.
//!
//! The state of `notify.event` is read from the store at every subscription, and `rachi-ipc` holds
//! the events that come meanwhile until it is sent (ADR-0033, rule 5). A change is announced while
//! the store is locked, so the events keep the order of the changes. With no client connected the
//! announcements go nowhere and the store keeps everything: the shell restarting loses nothing.
//!
//! `notify.view` is the same store as the shell draws it ([`NotifyView`]). A listener may not read
//! the store, so every change only wakes a thread of its own, which reads the store once the change
//! is done and publishes the whole view; changes that come together may give one view, and never
//! more than one in 100 ms ([`throttle`](super::throttle)): a view that has to wait is worked out
//! after the wait, so it carries the newest state. What the user has seen (`notify.seen`) lives
//! only as long as the daemon.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Instant;

use rachi_agent::AgentError;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use zbus::block_on;

use super::throttle::Throttle;
use super::topics::{
    self, ClearData, Cleared, DismissData, Dismissed, DndSet, ForgetData, Forgot, InvokeActionData,
    Invoked, NotifyEvent, NotifyState, NotifyView, SeenData, SetDndData,
};
use crate::daemon::Daemon;

/// The daemon as a service of `rachi-ipc`. Clones share one daemon.
#[derive(Clone)]
pub struct NotifyService {
    daemon: Arc<Daemon>,
    seen: Arc<AtomicU32>,
    wake: Arc<Mutex<Option<Sender<()>>>>,
}

impl NotifyService {
    pub fn new(daemon: Arc<Daemon>) -> Self {
        Self {
            daemon,
            seen: Arc::new(AtomicU32::new(0)),
            wake: Arc::new(Mutex::new(None)),
        }
    }

    /// Sends every change of the store, as it happens, to the subscribers of `notify.event`, and the
    /// view after it to those of `notify.view`.
    pub fn publish_through(&self, publisher: &Publisher) {
        let (sender, receiver) = mpsc::channel::<()>();
        let viewer = self.clone();
        let views = publisher.clone();
        let started = thread::Builder::new()
            .name("notify-view".to_owned())
            .spawn(move || {
                let mut throttle = Throttle::default();
                while receiver.recv().is_ok() {
                    thread::sleep(throttle.wait_at(Instant::now()));
                    while receiver.try_recv().is_ok() {}
                    throttle.sent_at(Instant::now());
                    if let Ok(data) = serde_json::to_value(viewer.view_now()) {
                        let _ = views.publish(topics::VIEW, data);
                    }
                }
            });
        if started.is_err() {
            return;
        }
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender.clone());
        let publisher = publisher.clone();
        self.daemon.on_change(Box::new(move |change| {
            if let Ok(data) = serde_json::to_value(NotifyEvent::of(change)) {
                let _ = publisher.publish(topics::EVENT, data);
            }
            let _ = sender.send(());
        }));
    }

    fn state_now(&self) -> NotifyState {
        self.daemon.with_store(|store| NotifyState::of(store))
    }

    fn view_now(&self) -> NotifyView {
        let seen = self.seen.load(Ordering::SeqCst);
        self.daemon.with_store(|store| NotifyView::of(store, seen))
    }

    fn republish(&self) {
        if let Some(sender) = self
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            let _ = sender.send(());
        }
    }

    fn see(&self) -> SeenData {
        let seen = self.view_now().newest();
        self.seen.fetch_max(seen, Ordering::SeqCst);
        self.republish();
        SeenData { seen }
    }

    fn clear(&self, data: &ClearData) -> Result<Cleared, AgentError> {
        if data.active {
            for id in self.daemon.active_ids() {
                block_on(self.daemon.dismiss(id)).map_err(failed)?;
            }
        }
        let removed = self.daemon.clear_history().map_err(failed)?;
        Ok(Cleared { removed })
    }

    fn answer(&self, request: &Request) -> Result<Value, AgentError> {
        match request.topic.as_str() {
            topics::STATE => json(&self.state_now()),
            topics::DISMISS => {
                let data: DismissData = data_of(request)?;
                let dismissed = block_on(self.daemon.dismiss(data.id)).map_err(failed)?;
                json(&Dismissed { dismissed })
            }
            topics::INVOKE_ACTION => {
                let data: InvokeActionData = data_of(request)?;
                let invoked =
                    block_on(self.daemon.invoke_action(data.id, &data.key)).map_err(failed)?;
                json(&Invoked { invoked })
            }
            topics::SET_DND => {
                let data: SetDndData = data_of(request)?;
                let changed = self.daemon.set_dnd(data.on).map_err(failed)?;
                json(&DndSet {
                    dnd: data.on,
                    changed,
                })
            }
            topics::CLEAR => {
                let data: ClearData = if request.data.is_null() {
                    ClearData::default()
                } else {
                    data_of(request)?
                };
                json(&self.clear(&data)?)
            }
            topics::VIEW => json(&self.view_now()),
            topics::SEEN => json(&self.see()),
            topics::FORGET => {
                let data: ForgetData = data_of(request)?;
                let forgotten = self.daemon.forget(data.id).map_err(failed)?;
                json(&Forgot { forgotten })
            }
            other => Err(
                AgentError::invalid_input(format!("`{other}` is not a request"))
                    .detail("argument", "topic")
                    .detail("value", other),
            ),
        }
    }
}

fn failed(error: impl std::fmt::Display) -> AgentError {
    AgentError::internal(error.to_string())
}

fn json(value: &impl Serialize) -> Result<Value, AgentError> {
    serde_json::to_value(value).map_err(AgentError::internal)
}

fn data_of<Data: DeserializeOwned>(request: &Request) -> Result<Data, AgentError> {
    serde_json::from_value(request.data.clone()).map_err(|cause| {
        AgentError::invalid_input(format!("the data of `{}`: {cause}", request.topic))
            .detail("argument", format!("{}.data", request.topic))
            .detail("value", request.data.to_string())
    })
}

impl Service for NotifyService {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: topics::SERVICE.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            topics: topics::ALL
                .iter()
                .map(|topic| (*topic).to_owned())
                .collect(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        let service = self.clone();
        let spawned = thread::Builder::new()
            .name("notify-request".to_owned())
            .spawn(move || {
                let answer = catch_unwind(AssertUnwindSafe(|| service.answer(&request)));
                reply.send(answer.unwrap_or_else(|_| {
                    Err(AgentError::internal(format!(
                        "the daemon broke off `{}`",
                        request.topic
                    )))
                }));
            });
        // A thread that cannot start drops the reply, which answers the client with `internal.error`.
        drop(spawned);
    }

    fn state(&self, topic: &str) -> Option<Value> {
        match topic {
            topics::EVENT => json(&self.state_now()).ok(),
            topics::VIEW => json(&self.view_now()).ok(),
            _ => None,
        }
    }
}
