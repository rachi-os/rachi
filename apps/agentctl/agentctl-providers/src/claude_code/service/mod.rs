//! Everything agentctl does for Claude Code accounts: the accounts, their limits, the
//! auto-switch loop, conversations that stopped at a limit, logins kept fresh.
//!
//! One `Service` owns the store and the master key (in memory only, wiped on `lock`).
//! Everything outside is a seam in `Seams`: the usage and profile endpoints, running a
//! plan, notifications, renewing a login, the clock, processes and windows. The service
//! does no I/O of its own beyond the store, `policy.toml`, Claude Code's login files and
//! `status.json`. Methods take `&mut self`; the daemon wraps the service in a lock.
//!
//! Auto-switch stays inside `claude-code`: accounts of other providers are not read, so
//! `fallback` in the policy has no effect yet (the service is not generic over providers).

mod accounts;
mod collect;
mod error;
mod logins;
mod meta;
mod resume;
mod seams;
mod sessions;
mod status;
#[cfg(test)]
mod tests;
mod tick;
mod waiting;

use std::path::PathBuf;

use agentctl_core::crypto::Key;
use agentctl_core::keys::KeySource;
use agentctl_core::paths::Paths;
use agentctl_core::policy::Policy;
use agentctl_core::store::{self, AccountId, Store};
use agentctl_core::time::Clock;
use rachi_agent::AgentError;
use serde_json::{Map, Value};

use super::ClaudeCode;
use super::profile::ProfileFetch;
use super::renew::Renewer;
use super::sessions::{Launcher, Processes, SessionDirs, Windows};
use super::usage::UsageFetch;

pub use error::errors as service_errors;
pub use error::errors::ALL as ERRORS;
pub use seams::{Ask, Followup, Notifier, PlanRunner, Urgency};
pub use sessions::{Opened, SessionRow};
pub use status::{
    AccountStatus, LimitStatus, LoginExpired, QueueEntry, Status, SubscriptionStatus,
};
pub use waiting::Waiting;

/// The provider id every account of this service lives under.
pub const PROVIDER: &str = "claude-code";

/// Probing an account again sooner than this is skipped (unless forced).
pub const PROBE_MIN_INTERVAL_MS: i64 = 60_000;
/// The plan rarely changes: one profile request every few hours.
pub const PROFILE_MIN_INTERVAL_MS: i64 = 6 * 3_600_000;
/// Continuations of one conversation per hour.
pub const CONTINUE_BUDGET: usize = 3;
/// Reset times this close are the same wait (the API rounds them).
pub const SAME_WAIT_MS: i64 = 15 * 60_000;
const HOUR_MS: i64 = 3_600_000;

/// Everything the service reaches outside through.
pub struct Seams {
    pub usage: Box<dyn UsageFetch + Send>,
    pub profile: Box<dyn ProfileFetch + Send>,
    pub runner: Box<dyn PlanRunner>,
    pub notifier: Box<dyn Notifier>,
    pub renewer: Box<dyn Renewer>,
    pub clock: Box<dyn Clock>,
    pub processes: Box<dyn Processes + Send>,
    pub windows: Box<dyn Windows + Send>,
    pub launcher: Launcher,
}

pub struct Service {
    paths: Paths,
    claude: ClaudeCode,
    dirs: SessionDirs,
    store: Store,
    seams: Seams,
    key: Option<Key>,
    waiting: Option<Waiting>,
    unknown_login: Option<String>,
    version: u64,
}

impl Service {
    pub fn new(paths: Paths, claude: ClaudeCode, seams: Seams) -> Service {
        let claude_dir = claude
            .paths()
            .credentials
            .parent()
            .map(PathBuf::from)
            .unwrap_or_default();
        Service {
            store: Store::new(&paths.data_dir),
            dirs: SessionDirs::new(&claude_dir),
            paths,
            claude,
            seams,
            key: None,
            waiting: None,
            unknown_login: None,
            version: 0,
        }
    }

    /// The store, for callers that read it (the daemon, tests).
    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn is_locked(&self) -> bool {
        self.key.is_none()
    }

    /// Checks `key` against the store, keeps it, and follows whoever is signed in.
    pub fn unlock(&mut self, key: Key) -> Result<Status, AgentError> {
        self.store.verify(&key)?;
        self.key = Some(key);
        self.sync_active()?;
        self.touch()?;
        self.status()
    }

    /// `unlock` with the key a key source holds; no key stored means no store to open.
    pub fn unlock_from(&mut self, source: &dyn KeySource) -> Result<Status, AgentError> {
        let key = source.load()?.ok_or_else(store::not_initialized)?;
        self.unlock(key)
    }

    /// Drops the key (the bytes are wiped) and the wait; nothing that needs it works until `unlock`.
    pub fn lock(&mut self) -> Result<Status, AgentError> {
        self.key = None;
        self.waiting = None;
        self.touch()?;
        self.status()
    }

    pub(super) fn need_key(&self) -> Result<Key, AgentError> {
        if !self.store.initialized() {
            return Err(store::not_initialized());
        }
        self.key.clone().ok_or_else(error::locked)
    }

    pub(super) fn account(&self, name: &str) -> Result<AccountId, AgentError> {
        AccountId::new(PROVIDER, name)
    }

    pub(super) fn now_ms(&self) -> i64 {
        self.seams.clock.now().millis()
    }

    pub(super) fn policy(&self) -> Result<Policy, AgentError> {
        Policy::load(&self.paths.config_dir.join("policy.toml"))
    }

    /// Changes `policy.toml` by `key = value` pairs; nothing is written when one is invalid.
    pub fn set_config(&mut self, changes: &[(&str, &str)]) -> Result<Status, AgentError> {
        let mut policy = self.policy()?;
        for (key, value) in changes {
            policy.set(key, value)?;
        }
        policy.save(&self.paths.config_dir.join("policy.toml"))?;
        if !policy.auto_switch {
            self.waiting = None;
        }
        let summary: Vec<String> = changes
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        self.log("config", &summary.join(", "))?;
        self.touch()?;
        self.status()
    }

    pub(super) fn log(&self, kind: &str, text: &str) -> Result<(), AgentError> {
        self.log_with(kind, text, Map::new())
    }

    pub(super) fn log_with(
        &self,
        kind: &str,
        text: &str,
        extra: Map<String, Value>,
    ) -> Result<(), AgentError> {
        self.store.log(kind, text, &extra).map(drop)
    }

    /// Logs unless the last history entry already says exactly this.
    pub(super) fn log_once(&mut self, kind: &str, text: &str) -> Result<(), AgentError> {
        let state = self.store.state()?;
        let repeated = state["history"]
            .as_array()
            .and_then(|history| history.last())
            .is_some_and(|last| last["text"].as_str() == Some(text));
        if !repeated {
            self.log(kind, text)?;
            self.touch()?;
        }
        Ok(())
    }

    /// Something changed: count it and rewrite `status.json`.
    pub(super) fn touch(&mut self) -> Result<(), AgentError> {
        self.version += 1;
        self.write_status()
    }

    pub(super) fn notify(&self, title: &str, body: &str, urgency: Urgency) {
        self.seams.notifier.send(title, body, urgency);
    }

    pub(super) fn identity_of(&self, login: &agentctl_core::provider::Login) -> Value {
        meta::identity_fields(&self.claude, login)
    }
}
