//! What the daemon's threads share: the service behind one lock, and what the passes of the
//! timer do with it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use agentctl_core::keys::key_source;
use agentctl_core::paths::Paths;
use agentctl_core::policy::Policy;
use agentctl_providers::claude_code::service::{Followup, Service, Status};
use rachi_agent::AgentError;
use rachi_ipc::server::Publisher;
use serde_json::Value;

use crate::real::Pressed;

/// The topic of the status: a request answers it, an event carries it after every change.
pub const STATUS_TOPIC: &str = "agentctl.status";

pub struct Daemon {
    service: Mutex<Service>,
    environment: HashMap<String, String>,
    paths: Paths,
    publisher: OnceLock<Publisher>,
    /// Whether the journal already says the daemon is locked: said once, not at every retry.
    lock_reported: AtomicBool,
}

impl Daemon {
    pub fn new(service: Service, environment: HashMap<String, String>, paths: Paths) -> Self {
        Self {
            service: Mutex::new(service),
            environment,
            paths,
            publisher: OnceLock::new(),
            lock_reported: AtomicBool::new(false),
        }
    }

    /// Where the events go; known only after the socket is bound.
    pub fn set_publisher(&self, publisher: Publisher) {
        drop(self.publisher.set(publisher));
    }

    /// The service. One caller at a time: a request waits while the timer collects limits
    /// (the service does its network calls inside its methods, so the lock is held during
    /// them). A panic in another thread does not make the service unusable.
    pub fn service(&self) -> MutexGuard<'_, Service> {
        self.service.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Opens the service with the key the key source holds.
    pub fn unlock_from_source(&self) -> Result<Status, AgentError> {
        let source = key_source(&self.environment, &self.paths);
        self.service().unlock_from(source.as_ref())
    }

    /// The status as an event to whoever subscribed: without the history, as `status.json`.
    pub fn publish_status(&self) {
        let Some(publisher) = self.publisher.get() else {
            return;
        };
        if let Ok(value) = self.status_value() {
            drop(publisher.publish(STATUS_TOPIC, value));
        }
    }

    /// The status as JSON without the history (which can be long).
    pub fn status_value(&self) -> Result<Value, AgentError> {
        let status = self.service().status()?;
        let mut value = serde_json::to_value(status).map_err(AgentError::internal)?;
        if let Some(root) = value.as_object_mut() {
            root.remove("history");
        }
        Ok(value)
    }

    /// The policy's intervals: how often to collect limits and how often to tick. A policy
    /// that cannot be read leaves the defaults; the next pass reads it again.
    pub fn intervals(&self) -> (Duration, Duration) {
        let policy = Policy::load(&self.paths.config_dir.join("policy.toml")).unwrap_or_default();
        (
            Duration::from_secs(policy.collect_interval_sec.max(1)),
            Duration::from_secs(policy.watch_interval_sec.max(1)),
        )
    }

    /// One collection of limits. A locked service tries the key source once more first (the
    /// keyring may have been opened since), and collects nothing while it stays locked.
    /// Whether the service holds the key afterwards (the timer asks again soon when not).
    pub fn collect_pass(&self) -> bool {
        if self.service().is_locked() {
            match self.unlock_from_source() {
                Ok(_) => self.lock_reported.store(false, Ordering::Relaxed),
                Err(error) => {
                    if !self.lock_reported.swap(true, Ordering::Relaxed) {
                        report("locked", &error);
                    }
                    return false;
                }
            }
        }
        let outcome = {
            let mut service = self.service();
            service
                .sync_active()
                .and_then(|_| service.collect(None, false))
        };
        match outcome {
            Ok(_) => self.publish_status(),
            Err(error) => report("collect failed", &error),
        }
        true
    }

    /// One pass of the auto-switch loop.
    pub fn tick_pass(&self) {
        let outcome = self.service().tick();
        match outcome {
            Ok(_) => self.publish_status(),
            Err(error) => report("tick failed", &error),
        }
    }

    /// A notification button was pressed.
    pub fn pressed(&self, pressed: &Pressed) {
        let outcome = self.service().follow_up(&pressed.followup, &pressed.choice);
        if let Err(error) = outcome {
            report("follow-up failed", &error);
        }
        self.publish_status();
    }

    /// Wipes the key and the wait (the daemon is stopping).
    pub fn lock(&self) {
        drop(self.service().lock());
    }
}

/// The people reading the journal see what went wrong; the daemon goes on.
fn report(what: &str, error: &AgentError) {
    eprintln!("agentctl daemon: {what}: {error}");
}

/// The follow-up a request names, as the service wants it.
pub fn followup_of(action: &str, session_id: Option<String>) -> Result<Followup, AgentError> {
    match (action, session_id) {
        ("continue", Some(session_id)) => Ok(Followup::Continue(session_id)),
        ("continue", None) => Err(AgentError::invalid_input("`continue` needs a `sessionId`")),
        ("sign_in", _) => Ok(Followup::SignIn),
        (other, _) => Err(AgentError::invalid_input(format!(
            "no follow-up action {other:?}: `continue` or `sign_in`"
        ))),
    }
}
