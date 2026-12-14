//! The gate of `rachi-ipc` for a daemon: plugin services get only the rights their manifests declare.
//!
//! [`PluginIpcGate`] is the [`rachi_ipc::gate::Gate`] a daemon puts in `Options.gate`. The daemon says
//! which right a request needs ([`Policy`]); the decision, the refusal and the journal are those of
//! [`Admission`].

use rachi_agent::AgentError;
use rachi_ipc::gate::Gate as IpcGate;

use crate::denials::DenialJournal;
use crate::gate::Right;
use crate::identity::Resolver;

use crate::admission::Admission;
pub use crate::admission::PluginPlace;

/// What a daemon asks of its plugins.
pub struct Policy {
    /// The right a subscription needs, whatever the topics.
    pub subscription: Right,
    /// The right a request to this topic needs.
    pub request: fn(&str) -> Right,
}

pub struct PluginIpcGate<R: Resolver> {
    policy: Policy,
    admission: Admission<R>,
}

impl<R: Resolver> PluginIpcGate<R> {
    pub fn new(
        resolver: R,
        places: Vec<PluginPlace>,
        policy: Policy,
        journal: DenialJournal,
    ) -> Self {
        Self {
            policy,
            admission: Admission::new(resolver, places, journal),
        }
    }

    /// Looks at the revision files at every decision (tests).
    pub fn always_refreshing(mut self) -> Self {
        self.admission = self.admission.always_refreshing();
        self
    }
}

impl<R: Resolver + Send + Sync + 'static> IpcGate for PluginIpcGate<R> {
    fn admit_request(&self, pid: u32, topic: &str) -> Result<(), AgentError> {
        self.admission.admit(pid, &(self.policy.request)(topic))
    }

    fn admit_subscription(&self, pid: u32, _topics: &[&str]) -> Result<(), AgentError> {
        self.admission.admit(pid, &self.policy.subscription)
    }
}
