//! The accounts: saving the live login, switching, removing, renaming, turning off.

use agentctl_core::provider::{Activation, Provider as _, not_signed_in};
use agentctl_core::store;
use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use super::meta::login_expires;
use super::status::{PERIOD_WORDS, Status, parse_period};
use super::{PROVIDER, Service};
use crate::claude_code::ClaudeCode;

impl Service {
    /// Makes the active account follow whoever is really signed in, and keeps the tokens
    /// Claude Code refreshed since the login was saved (unless the saved ones are newer).
    pub fn sync_active(&mut self) -> Result<Option<String>, AgentError> {
        let active = self.active_name()?;
        let Some(live) = self.claude.read_live()? else {
            self.unknown_login = None;
            return Ok(active);
        };
        let identity = self.claude.identity(&live);
        let Some(name) = self.store.find_by_uuid(PROVIDER, &identity.uuid)? else {
            self.unknown_login = Some(if identity.email.is_empty() {
                "unknown login".to_string()
            } else {
                identity.email
            });
            if active.is_some() {
                self.store.set_active(PROVIDER, None)?;
                self.touch()?;
            }
            return Ok(None);
        };
        self.unknown_login = None;
        if let Some(key) = self.key.clone() {
            let stored = self.store.load_login(&key, &self.account(&name)?)?;
            let stored = agentctl_core::provider::Login::new(stored);
            if !ClaudeCode::same_tokens(&stored, &live)
                && login_expires(&live) >= login_expires(&stored)
            {
                self.store
                    .save_login(&key, &self.account(&name)?, live.value())?;
                if login_expires(&live) > self.now_ms() {
                    self.login_ok(&name)?;
                }
            }
        }
        self.patch(&name, self.identity_of(&live))?;
        if active.as_deref() != Some(name.as_str()) {
            self.mark_active(&name)?;
            if let Some(previous) = active {
                self.log(
                    "drift",
                    &format!("the login changed outside agentctl: {previous} -> {name}"),
                )?;
            }
            self.touch()?;
        }
        Ok(Some(name))
    }

    /// Saves the login Claude Code uses now under `name` and makes it active. The same login
    /// under another name is refused; so is another login under a taken name unless `replace`.
    pub fn add(&mut self, name: &str, replace: bool) -> Result<Status, AgentError> {
        let key = self.need_key()?;
        let id = self.account(name)?;
        let live = self
            .claude
            .read_live()?
            .ok_or_else(|| not_signed_in(PROVIDER))?;
        let identity = self.claude.identity(&live);
        let existing = self.store.find_by_uuid(PROVIDER, &identity.uuid)?;
        if let Some(other) = existing.as_deref().filter(|other| *other != name) {
            return Err(AgentError::invalid_input(format!(
                "this login ({}) is already saved as {other:?}",
                identity.email
            )));
        }
        if self.store.exists(&id) && existing.as_deref() != Some(name) && !replace {
            return Err(AgentError::invalid_input(format!(
                "account {name:?} already exists and holds another login"
            )));
        }
        self.store.save_login(&key, &id, live.value())?;
        let mut facts = self.identity_of(&live);
        facts["addedAt"] = json!(self.now_ms());
        self.patch(name, facts)?;
        self.mark_active(name)?;
        self.unknown_login = None;
        self.log("add", &format!("saved account {name} ({})", identity.email))?;
        self.touch()?;
        self.collect(Some(&[name]), true)
    }

    pub fn remove(&mut self, name: &str) -> Result<Status, AgentError> {
        self.need_key()?;
        self.store.remove(&self.account(name)?)?;
        self.log("remove", &format!("removed account {name}"))?;
        self.touch()?;
        self.status()
    }

    pub fn rename(&mut self, old: &str, new: &str) -> Result<Status, AgentError> {
        let key = self.need_key()?;
        self.store.rename(&key, &self.account(old)?, new)?;
        self.log("rename", &format!("{old} -> {new}"))?;
        self.touch()?;
        self.status()
    }

    /// Makes `name` the live login. Only the login is swapped; the tokens Claude Code
    /// refreshed for the account being left are saved first (`sync_active`).
    pub fn use_account(&mut self, name: &str, reason: &str) -> Result<Status, AgentError> {
        let key = self.need_key()?;
        let id = self.account(name)?;
        if !self.store.exists(&id) {
            return Err(store::not_found(&id));
        }
        let current = self.sync_active()?;
        if current.as_deref() != Some(name) {
            let target = agentctl_core::provider::Login::new(self.store.load_login(&key, &id)?);
            self.claude.activate(&target, Activation::File)?;
            self.mark_active(name)?;
            let mut extra = Map::new();
            extra.insert("target".to_string(), Value::from(name));
            extra.insert(
                "source".to_string(),
                current.as_deref().map_or(Value::Null, Value::from),
            );
            self.log_with(
                "switch",
                &format!("{} -> {name} ({reason})", current.as_deref().unwrap_or("-")),
                extra,
            )?;
            self.touch()?;
        }
        self.collect(Some(&[name]), true)
    }

    /// Turns an account off with one switch: no probes, no renewals, never a target. The
    /// login stays saved and `use_account` still works; with auto-switch on, turning the
    /// active account off makes the next pass move to another one.
    pub fn set_enabled(&mut self, name: &str, on: bool) -> Result<Status, AgentError> {
        self.require_account(name)?;
        self.patch(name, json!({ "disabled": !on }))?;
        let (kind, text) = if on {
            ("enable", format!("account {name} turned on"))
        } else {
            (
                "disable",
                format!("account {name} turned off: auto-switch skips it"),
            )
        };
        let mut extra = Map::new();
        extra.insert("account".to_string(), Value::from(name));
        self.log_with(kind, &text, extra)?;
        self.touch()?;
        self.status()
    }

    /// How often the subscription is paid for, which is what dates the renewal.
    pub fn set_billing(&mut self, name: &str, period: &str) -> Result<Status, AgentError> {
        self.require_account(name)?;
        if parse_period(period).is_none() {
            let words: Vec<&str> = PERIOD_WORDS.iter().map(|(word, _)| *word).collect();
            return Err(AgentError::invalid_input(format!(
                "billing period: one of {}",
                words.join(", ")
            )));
        }
        self.patch(name, json!({ "billingPeriod": period }))?;
        let mut extra = Map::new();
        extra.insert("account".to_string(), Value::from(name));
        self.log_with(
            "billing",
            &format!("{name}: billing period is {period}"),
            extra,
        )?;
        self.touch()?;
        self.status()
    }

    fn require_account(&self, name: &str) -> Result<(), AgentError> {
        let id = self.account(name)?;
        if self.store.exists(&id) {
            Ok(())
        } else {
            Err(store::not_found(&id))
        }
    }
}
