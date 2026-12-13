//! `meta.json` and `state.json`: plain JSON next to the encrypted logins.

use std::time::{SystemTime, UNIX_EPOCH};

use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use super::Store;
use super::error::io_failure;
use super::id::{AccountId, ProviderId};
use crate::fsutil::{read_json, write_json};

/// How many history entries `save_state` keeps.
pub const HISTORY_LIMIT: usize = 300;
const META_FILE: &str = "meta.json";
const STATE_FILE: &str = "state.json";

pub(super) fn now_ms() -> u64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// An object under `key`, made (or replaced, when it is something else) on the way.
fn object_mut<'a>(parent: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    let slot = parent.entry(key.to_owned()).or_insert_with(|| json!({}));
    if !slot.is_object() {
        *slot = json!({});
    }
    slot.as_object_mut()
        .expect("the slot was just made an object")
}

/// The `{name: {...}}` map of one provider inside a meta document.
pub(super) fn meta_entries_mut<'a>(
    meta: &'a mut Value,
    provider: &str,
) -> &'a mut Map<String, Value> {
    let root = root_mut(meta);
    let accounts = object_mut(root, "accounts");
    object_mut(accounts, provider)
}

fn root_mut(document: &mut Value) -> &mut Map<String, Value> {
    if !document.is_object() {
        *document = json!({});
    }
    document
        .as_object_mut()
        .expect("the document was just made an object")
}

pub(super) fn active<'a>(state: &'a Value, provider: &str) -> Option<&'a str> {
    state.get("active")?.get(provider)?.as_str()
}

pub(super) fn set_active(state: &mut Value, provider: &str, name: Option<&str>) {
    let active = object_mut(root_mut(state), "active");
    active.insert(provider.to_owned(), name.map_or(Value::Null, Value::from));
}

fn with_state_defaults(mut state: Value) -> Value {
    let root = root_mut(&mut state);
    object_mut(root, "active");
    for (key, default) in [
        ("history", json!([])),
        ("handled", json!({})),
        ("resumeQueue", json!({})),
    ] {
        root.entry(key.to_owned()).or_insert(default);
    }
    state
}

impl Store {
    /// `{"accounts": {<provider>: {<name>: {...}}}}`.
    pub fn meta(&self) -> Result<Value, AgentError> {
        let mut meta = read_json(&self.data_dir.join(META_FILE))
            .map_err(|cause| io_failure("read meta.json", cause))?
            .unwrap_or_else(|| json!({}));
        object_mut(root_mut(&mut meta), "accounts");
        Ok(meta)
    }

    pub fn save_meta(&self, meta: &Value) -> Result<(), AgentError> {
        write_json(&self.data_dir.join(META_FILE), meta)
            .map_err(|cause| io_failure("write meta.json", cause))
    }

    /// Merges `fields` (a JSON object) into the meta entry of an account.
    pub fn update_account_meta(
        &self,
        id: &AccountId,
        fields: &Map<String, Value>,
    ) -> Result<(), AgentError> {
        let mut meta = self.meta()?;
        let entries = meta_entries_mut(&mut meta, id.provider());
        let entry = object_mut(entries, id.name());
        for (field, value) in fields {
            entry.insert(field.clone(), value.clone());
        }
        self.save_meta(&meta)
    }

    /// `{"active": {<provider>: name|null}, "history": [...], "handled": {}, "resumeQueue": {}}`.
    pub fn state(&self) -> Result<Value, AgentError> {
        let state = read_json(&self.data_dir.join(STATE_FILE))
            .map_err(|cause| io_failure("read state.json", cause))?
            .unwrap_or_else(|| json!({}));
        Ok(with_state_defaults(state))
    }

    /// Writes the state, keeping the last `HISTORY_LIMIT` history entries.
    pub fn save_state(&self, state: Value) -> Result<(), AgentError> {
        let mut state = with_state_defaults(state);
        if let Some(history) = state["history"].as_array_mut()
            && history.len() > HISTORY_LIMIT
        {
            history.drain(..history.len() - HISTORY_LIMIT);
        }
        write_json(&self.data_dir.join(STATE_FILE), &state)
            .map_err(|cause| io_failure("write state.json", cause))
    }

    /// The account that is active for a provider.
    pub fn active(&self, provider: &str) -> Result<Option<String>, AgentError> {
        let provider = ProviderId::new(provider)?;
        let state = self.state()?;
        Ok(active(&state, provider.as_str()).map(str::to_owned))
    }

    pub fn set_active(&self, provider: &str, name: Option<&str>) -> Result<(), AgentError> {
        let provider = ProviderId::new(provider)?;
        let mut state = self.state()?;
        set_active(&mut state, provider.as_str(), name);
        self.save_state(state)
    }

    /// Appends `{at, kind, text, ...extra}` to the history and returns it.
    pub fn log(
        &self,
        kind: &str,
        text: &str,
        extra: &Map<String, Value>,
    ) -> Result<Value, AgentError> {
        let mut entry = Map::new();
        entry.insert("at".to_owned(), Value::from(now_ms()));
        entry.insert("kind".to_owned(), Value::from(kind));
        entry.insert("text".to_owned(), Value::from(text));
        entry.extend(
            extra
                .iter()
                .map(|(field, value)| (field.clone(), value.clone())),
        );
        let entry = Value::Object(entry);
        let mut state = self.state()?;
        if let Some(history) = state["history"].as_array_mut() {
            history.push(entry.clone());
        }
        self.save_state(state)?;
        Ok(entry)
    }

    /// The account of a provider whose meta carries `uuid` and whose blob exists.
    pub fn find_by_uuid(&self, provider: &str, uuid: &str) -> Result<Option<String>, AgentError> {
        if uuid.is_empty() {
            return Ok(None);
        }
        let provider = ProviderId::new(provider)?;
        let names = self.names(provider.as_str())?;
        let mut meta = self.meta()?;
        let entries = meta_entries_mut(&mut meta, provider.as_str());
        Ok(entries
            .iter()
            .find(|(name, info)| {
                info.get("uuid").and_then(Value::as_str) == Some(uuid) && names.contains(name)
            })
            .map(|(name, _)| name.clone()))
    }
}
