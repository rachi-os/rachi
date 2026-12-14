//! The service of `lock.sock`: whether the session is locked, as the lock process says.

use std::sync::{Arc, Mutex, PoisonError};

use rachi_agent::AgentError;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::topics;

/// The state document of `lock.state` and `lock.event`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockState {
    /// `true` once the compositor confirmed the lock. A process that was just (re)started says
    /// `false` until it holds the lock again.
    pub locked: bool,
}

#[derive(Default)]
pub struct LockService {
    state: Mutex<LockState>,
}

impl LockService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state_now(&self) -> LockState {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remember(&self, locked: bool) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = state.locked != locked;
        state.locked = locked;
        changed
    }

    fn document(&self) -> Option<Value> {
        serde_json::to_value(self.state_now()).ok()
    }
}

impl Service for LockService {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: topics::SERVICE.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            topics: topics::ALL.map(str::to_owned).to_vec(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        reply.send(match request.topic.as_str() {
            topics::STATE => self.document().ok_or_else(|| AgentError::internal("state")),
            other => Err(AgentError::invalid_input(format!(
                "`{other}` is not a request: lock answers lock.state"
            ))
            .detail("argument", "topic")
            .detail("value", other.to_owned())),
        });
    }

    fn state(&self, topic: &str) -> Option<Value> {
        (topic == topics::EVENT).then(|| self.document()).flatten()
    }
}

/// How the lock process (or a fake of it) tells that the session is locked or not.
pub struct LockSignal {
    service: Arc<LockService>,
    publisher: Publisher,
}

impl LockSignal {
    pub fn new(service: Arc<LockService>, publisher: Publisher) -> Self {
        Self { service, publisher }
    }

    /// Remembers the state, then sends it to the subscribers when it changed.
    pub fn set(&self, locked: bool) {
        if self.service.remember(locked)
            && let Ok(data) = serde_json::to_value(LockState { locked })
        {
            let _ = self.publisher.publish(topics::EVENT, data);
        }
    }
}
