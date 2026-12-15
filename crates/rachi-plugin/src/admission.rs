//! One decision of the privileged side, shared by every gate (ipc, polkit): may this peer use this right?
//!
//! [`Admission`] owns the [`Gate`] and the places plugins are installed to. It asks [`Gate`] over the peer's
//! cgroup, refuses with `auth.required` (code 3, `details.plugin` and `details.right`) and journals the
//! denial. A peer that is not a plugin service is never touched. A peer nobody can look up (its
//! process is gone) is refused with the same error, without a plugin to name.
//!
//! The allowlist is rebuilt from the installed plugins of the given places when the `revision.json` of
//! any place changed (05.3); the files are looked at at most once per [`REFRESH_EVERY`], so a busy
//! daemon does not read two files per request.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use rachi_agent::AgentError;
use rachi_agent::ids;

use crate::denials::DenialJournal;
use crate::gate::{Allowlist, Decision, Gate, Right};
use crate::identity::Resolver;
use crate::installed::scan;
use crate::revision::{self, PlaceState};

/// How often the revision files are looked at.
pub const REFRESH_EVERY: Duration = Duration::from_secs(1);

/// One place plugins are installed to.
#[derive(Clone, Debug)]
pub struct PluginPlace {
    pub plugins_dir: PathBuf,
    pub receipts_dir: PathBuf,
}

impl PluginPlace {
    fn revision_file(&self) -> PathBuf {
        self.receipts_dir.join("revision.json")
    }
}

struct Current<R: Resolver> {
    gate: Gate<R>,
    revisions: Vec<PlaceState>,
    looked_at: Instant,
}

pub struct Admission<R: Resolver> {
    places: Vec<PluginPlace>,
    journal: DenialJournal,
    refresh_every: Duration,
    current: Mutex<Current<R>>,
}

fn revisions_of(places: &[PluginPlace]) -> Vec<PlaceState> {
    places
        .iter()
        .map(|place| revision::read(&place.revision_file()))
        .collect()
}

fn allowlist_of(places: &[PluginPlace]) -> Allowlist {
    let plugins: Vec<_> = places
        .iter()
        .flat_map(|place| scan(&place.plugins_dir, &place.receipts_dir).loaded)
        .collect();
    Allowlist::from_manifests(plugins.iter().map(|plugin| &plugin.manifest))
}

impl<R: Resolver> Admission<R> {
    pub fn new(resolver: R, places: Vec<PluginPlace>, journal: DenialJournal) -> Self {
        let current = Current {
            gate: Gate::new(resolver, allowlist_of(&places)),
            revisions: revisions_of(&places),
            looked_at: Instant::now(),
        };
        Self {
            places,
            journal,
            refresh_every: REFRESH_EVERY,
            current: Mutex::new(current),
        }
    }

    /// Looks at the revision files at every decision (tests).
    pub fn always_refreshing(mut self) -> Self {
        self.refresh_every = Duration::ZERO;
        self
    }

    fn decide(&self, pid: u32, right: &Right) -> Decision {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if current.looked_at.elapsed() >= self.refresh_every {
            current.looked_at = Instant::now();
            let revisions = revisions_of(&self.places);
            if revisions != current.revisions {
                current.revisions = revisions;
                current.gate.replace_allowlist(allowlist_of(&self.places));
            }
        }
        current.gate.decide(pid, right)
    }

    /// `Ok` for a peer that is not a plugin or declared `right`; else `auth.required`, journaled
    /// when there is a plugin to name.
    pub fn admit(&self, pid: u32, right: &Right) -> Result<(), AgentError> {
        match self.decide(pid, right) {
            Decision::NotAPlugin | Decision::Allowed => Ok(()),
            Decision::Denied { plugin, right } => {
                self.journal.record(&plugin, &right.label());
                Err(denied(&plugin, &right))
            }
            Decision::Unidentified { right } => Err(unidentified(&right)),
        }
    }
}

/// The refusal of a right a plugin did not declare.
pub(crate) fn denied(plugin: &str, right: &Right) -> AgentError {
    AgentError::new(
        ids::AUTH_REQUIRED,
        format!(
            "plugin {plugin} did not declare the right {}",
            right.label()
        ),
    )
    .detail("plugin", plugin)
    .detail("right", right.label())
}

/// The refusal of a peer nobody can look up.
pub(crate) fn unidentified(right: &Right) -> AgentError {
    AgentError::new(
        ids::AUTH_REQUIRED,
        format!(
            "the process that asked for {} is gone, so it cannot be told from a plugin service",
            right.label()
        ),
    )
    .detail("right", right.label())
}
