//! The service of `osd.sock`: the state of `osd.event` and the sink that fills it.

use std::sync::{Arc, Mutex, PoisonError};

use rachi_agent::AgentError;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde_json::Value;

use crate::event::{OsdEvent, OsdState};
use crate::publisher::Sink;
use crate::topics;

/// Holds the last event of each kind for subscribers that come later (ADR-0033, state first).
#[derive(Default)]
pub struct OsdService {
    state: Mutex<OsdState>,
}

impl OsdService {
    pub fn new() -> Self {
        Self::default()
    }

    fn state_now(&self) -> OsdState {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn remember(&self, event: &OsdEvent) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apply(event);
    }
}

impl Service for OsdService {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: topics::SERVICE.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            topics: topics::ALL.map(str::to_owned).to_vec(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        reply.send(Err(AgentError::invalid_input(format!(
            "`{}` is not a request: osd has events only",
            request.topic
        ))
        .detail("argument", "topic")
        .detail("value", request.topic)));
    }

    fn state(&self, topic: &str) -> Option<Value> {
        (topic == topics::EVENT)
            .then(|| serde_json::to_value(self.state_now()).ok())
            .flatten()
    }
}

/// Remembers an event in the service, then sends it to the subscribers.
pub struct IpcSink {
    service: Arc<OsdService>,
    publisher: Publisher,
}

impl IpcSink {
    pub fn new(service: Arc<OsdService>, publisher: Publisher) -> Self {
        Self { service, publisher }
    }
}

impl Sink for IpcSink {
    fn send(&mut self, event: &OsdEvent) {
        self.service.remember(event);
        if let Ok(data) = serde_json::to_value(event) {
            let _ = self.publisher.publish(topics::EVENT, data);
        }
    }
}
