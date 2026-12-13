//! Claude Code (`claude-code`): the login Claude Code keeps in
//! `.credentials.json` and `.claude.json`.

mod files;
mod oauth;
mod paths;
mod plan;
pub mod profile;
pub mod renew;
pub mod service;
pub mod sessions;
#[cfg(test)]
mod tests;
pub mod usage;

use std::collections::HashMap;
use std::path::Path;

use agentctl_core::provider::{Activation, Caps, Identity, Login, Provider, unsupported};
use rachi_agent::AgentError;
use serde_json::Value;

pub use files::{ACCOUNT_KEY, OAUTH_KEY};
pub use paths::ClaudePaths;
pub use plan::plan_label;

const ID: &str = "claude-code";

/// The Claude Code adapter.
#[derive(Clone, Debug)]
pub struct ClaudeCode {
    paths: ClaudePaths,
}

impl ClaudeCode {
    pub fn new(paths: ClaudePaths) -> Self {
        Self { paths }
    }

    /// Paths from an environment map (`CLAUDE_CONFIG_DIR`) and the home.
    pub fn from_env(env: &HashMap<String, String>, home: &Path) -> Self {
        Self::new(ClaudePaths::from_env(env, home))
    }

    pub fn paths(&self) -> &ClaudePaths {
        &self.paths
    }

    /// Whether two logins carry the same tokens: a refreshed login differs.
    pub fn same_tokens(left: &Login, right: &Login) -> bool {
        ["accessToken", "refreshToken", "expiresAt"]
            .iter()
            .all(|key| oauth_field(left, key) == oauth_field(right, key))
    }
}

impl Provider for ClaudeCode {
    fn id(&self) -> &'static str {
        ID
    }

    fn caps(&self) -> Caps {
        Caps {
            activate_file: true,
            ..Caps::default()
        }
    }

    fn read_live(&self) -> Result<Option<Login>, AgentError> {
        files::read_live(&self.paths)
    }

    fn activate(&self, login: &Login, how: Activation) -> Result<(), AgentError> {
        match how {
            Activation::File => files::write_live(&self.paths, login),
            Activation::Env => Err(unsupported(ID, "activate_env")),
        }
    }

    fn identity(&self, login: &Login) -> Identity {
        let oauth = login.value().get(OAUTH_KEY);
        let account = login.value().get(ACCOUNT_KEY);
        let account_text = |key: &str| text(account, key);
        let tier = match account_text("organizationRateLimitTier") {
            tier if !tier.is_empty() => tier,
            _ => text(oauth, "rateLimitTier"),
        };
        Identity {
            uuid: account_text("accountUuid"),
            email: account_text("emailAddress"),
            display_name: account_text("displayName"),
            org: account_text("organizationName"),
            plan: plan_label(
                tier.trim(),
                account_text("organizationType").trim(),
                text(oauth, "subscriptionType").trim(),
            ),
            expires_at: millis(oauth, "expiresAt"),
            refresh_expires_at: millis(oauth, "refreshTokenExpiresAt"),
        }
    }
}

fn oauth_field<'login>(login: &'login Login, key: &str) -> Option<&'login Value> {
    login.value().get(OAUTH_KEY)?.get(key)
}

fn text(object: Option<&Value>, key: &str) -> String {
    object
        .and_then(|fields| fields.get(key))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn millis(object: Option<&Value>, key: &str) -> u64 {
    object
        .and_then(|fields| fields.get(key))
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_f64().map(|float| float as u64))
        })
        .unwrap_or(0)
}
