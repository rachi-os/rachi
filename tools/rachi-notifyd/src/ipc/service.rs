//! The service: the reads and the commands answer from the daemon, `notify.event` carries what the
//! daemon announces.
//!
//! The state of `notify.event` is read from the store at every subscription, and `rachi-ipc` holds
//! the events that come meanwhile until it is sent (ADR-0033, rule 5). A change is announced while
//! the store is locked, so the events keep the order of the changes. With no client connected the
//! announcements go nowhere and the store keeps everything: the shell restarting loses nothing.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::thread;

use rachi_agent::AgentError;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use zbus::block_on;

use super::topics::{
    self, Cleared, DismissData, Dismissed, DndSet, InvokeActionData, Invoked, NotifyEvent,
    NotifyState, SetDndData,
};
use crate::daemon::Daemon;

/// The daemon as a service of `rachi-ipc`. Clones share one daemon.
#[derive(Clone)]
pub struct NotifyService {
    daemon: Arc<Daemon>,
}

impl NotifyService {
    pub fn new(daemon: Arc<Daemon>) -> Self {
        Self { daemon }
    }

    /// Sends every change of the store, as it happens, to the subscribers of `notify.event`.
    pub fn publish_through(&self, publisher: &Publisher) {
        let publisher = publisher.clone();
        self.daemon.on_change(Box::new(move |change| {
            if let Ok(data) = serde_json::to_value(NotifyEvent::of(change)) {
                let _ = publisher.publish(topics::EVENT, data);
            }
        }));
    }

    fn state_now(&self) -> NotifyState {
        self.daemon.with_store(|store| NotifyState::of(store))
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
                let removed = self.daemon.clear_history().map_err(failed)?;
                json(&Cleared { removed })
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
            _ => None,
        }
    }
}
