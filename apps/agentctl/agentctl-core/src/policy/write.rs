//! A policy as data again: JSON for the status, TOML for `policy.toml`.
//! The keys are the ones `Policy::set` accepts, so what is written is read back unchanged.

use std::path::Path;

use rachi_agent::AgentError;
use serde_json::{Value, json};

use super::settings::{InteractiveMode, OnAllExhausted, Policy};
use crate::fsutil::write_atomic;

impl InteractiveMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Restart => "restart",
            Self::Off => "off",
        }
    }
}

impl OnAllExhausted {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wait => "wait",
            Self::Notify => "notify",
        }
    }
}

impl Policy {
    /// Every setting under its `policy.toml` key.
    pub fn to_value(&self) -> Value {
        json!({
            "auto_switch": self.auto_switch,
            "dry_run": self.dry_run,
            "switch_at": self.switch_at,
            "continue_message": self.continue_message,
            "interactive_mode": self.interactive_mode.as_str(),
            "on_all_exhausted": self.on_all_exhausted.as_str(),
            "collect_interval_sec": self.collect_interval_sec,
            "watch_interval_sec": self.watch_interval_sec,
            "keep_logins_fresh": self.keep_logins_fresh,
            "renew_interval_sec": self.renew_interval_sec,
            "fallback": self.fallback.iter().map(ToString::to_string).collect::<Vec<_>>(),
        })
    }

    pub fn to_toml(&self) -> Result<String, AgentError> {
        toml::to_string(&self.to_value()).map_err(AgentError::internal)
    }

    /// Writes `policy.toml` atomically, the whole file at once.
    pub fn save(&self, path: &Path) -> Result<(), AgentError> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory).map_err(AgentError::internal)?;
        }
        write_atomic(path, self.to_toml()?.as_bytes()).map_err(AgentError::internal)
    }
}
