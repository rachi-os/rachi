//! The gate of `rachi-ipc` for a daemon: plugin services get only the rights their manifests declare.
//!
//! [`PluginIpcGate`] is the [`rachi_ipc::gate::Gate`] a daemon puts in `Options.gate`. The daemon says
//! which right a request needs ([`Policy`]); the decision, the refusal and the journal are those of
//! [`Admission`].

use std::sync::Arc;

use rachi_agent::AgentError;
use rachi_ipc::gate::Gate as IpcGate;
use rachi_paths::{SystemPaths, UserPaths};

use crate::denials::DenialJournal;
use crate::gate::Right;
use crate::identity::{ProcResolver, Resolver};

use crate::admission::Admission;
pub use crate::admission::PluginPlace;

/// What a daemon asks of its plugins.
pub struct Policy {
    /// The right a subscription needs, whatever the topics.
    pub subscription: Right,
    /// The right a request to this topic needs.
    pub request: fn(&str) -> Right,
}

/// The gate of a daemon of the user: the plugins installed for the user and for the system, the
/// denials journaled in the state directory of the user. Without a home directory there is no
/// journal and no user plugins, and no gate is made.
///
/// `system` is where the plugins of the system are looked for, and a daemon of tests may be given
/// another root for it. The peers are processes of the running kernel whatever that root is, so
/// their control groups are always read from the real one.
pub fn user_gate(system: &SystemPaths, policy: Policy) -> Option<Arc<dyn IpcGate>> {
    let user = UserPaths::from_env()?;
    let places = vec![
        PluginPlace {
            plugins_dir: user.plugins_dir(),
            receipts_dir: user.plugin_receipts_dir(),
        },
        PluginPlace {
            plugins_dir: system.plugins_dir(),
            receipts_dir: system.plugin_receipts_dir(),
        },
    ];
    Some(Arc::new(PluginIpcGate::new(
        ProcResolver::new(SystemPaths::default()),
        places,
        policy,
        DenialJournal::new(user.plugin_denials_file()),
    )))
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
