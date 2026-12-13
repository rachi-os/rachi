//! Reading and writing the per-account facts in `meta.json`, and reading the state document.

use agentctl_core::provider::{Login, Provider as _};
use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use super::{PROVIDER, Service};
use crate::claude_code::profile::Snapshot;
use crate::claude_code::{ACCOUNT_KEY, ClaudeCode, OAUTH_KEY};

/// A text field; missing is empty.
pub(super) fn text(info: &Map<String, Value>, key: &str) -> String {
    info.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A number field in whole units; missing or unreadable is 0.
pub(super) fn number(info: &Map<String, Value>, key: &str) -> i64 {
    info.get(key)
        .and_then(|value| {
            value
                .as_i64()
                .or_else(|| value.as_f64().map(|float| float as i64))
        })
        .unwrap_or(0)
}

/// A flag field; missing and `null` are false.
pub(super) fn flag(info: &Map<String, Value>, key: &str) -> bool {
    info.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// The public facts of a login as they are kept in meta: the identity and the
/// subscription the login files say.
pub(super) fn identity_fields(claude: &ClaudeCode, login: &Login) -> Value {
    let identity = claude.identity(login);
    let oauth = &login.value()[OAUTH_KEY];
    let account = &login.value()[ACCOUNT_KEY];
    json!({
        "uuid": identity.uuid,
        "email": identity.email,
        "displayName": identity.display_name,
        "org": identity.org,
        "plan": identity.plan,
        "expiresAt": identity.expires_at,
        "refreshExpiresAt": identity.refresh_expires_at,
        "subscription": Snapshot::from_login(oauth, account).to_json(),
    })
}

/// The access token expiry of a login, epoch ms.
pub(super) fn login_expires(login: &Login) -> i64 {
    number(
        login.value()[OAUTH_KEY].as_object().unwrap_or(&Map::new()),
        "expiresAt",
    )
}

impl Service {
    /// The meta entries of every account of this provider.
    pub(super) fn infos(&self) -> Result<Map<String, Value>, AgentError> {
        let meta = self.store.meta()?;
        Ok(meta["accounts"][PROVIDER]
            .as_object()
            .cloned()
            .unwrap_or_default())
    }

    pub(super) fn info(&self, name: &str) -> Result<Map<String, Value>, AgentError> {
        Ok(self
            .infos()?
            .remove(name)
            .and_then(into_object)
            .unwrap_or_default())
    }

    /// Merges `fields` (a JSON object) into the meta of one account.
    pub(super) fn patch(&self, name: &str, fields: Value) -> Result<(), AgentError> {
        let Value::Object(fields) = fields else {
            return Err(AgentError::internal("account facts are not an object"));
        };
        self.store
            .update_account_meta(&self.account(name)?, &fields)
    }

    /// The active account of this provider.
    pub(super) fn active_name(&self) -> Result<Option<String>, AgentError> {
        self.store.active(PROVIDER)
    }

    /// Makes `name` active and remembers since when.
    pub(super) fn mark_active(&self, name: &str) -> Result<(), AgentError> {
        let mut state = self.store.state()?;
        state["active"][PROVIDER] = Value::from(name);
        state["activeSince"][PROVIDER] = Value::from(self.now_ms());
        self.store.save_state(state)
    }

    pub(super) fn active_since(&self) -> Result<i64, AgentError> {
        Ok(self.store.state()?["activeSince"][PROVIDER]
            .as_i64()
            .unwrap_or(0))
    }

    /// A map of the state document (`handled`, `resumeQueue`).
    pub(super) fn state_map(&self, key: &str) -> Result<Map<String, Value>, AgentError> {
        Ok(self.store.state()?[key]
            .as_object()
            .cloned()
            .unwrap_or_default())
    }
}

fn into_object(value: Value) -> Option<Map<String, Value>> {
    match value {
        Value::Object(fields) => Some(fields),
        _ => None,
    }
}
