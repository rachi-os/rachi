use std::collections::HashMap;

use rachi_agent::AgentError;
use secret_service::blocking::{Collection, SecretService};
use secret_service::{EncryptionType, Error};

use super::{KeySource, errors};
use crate::crypto::Key;

const LABEL: &str = "agentctl master key";
const CONTENT_TYPE: &str = "application/octet-stream";

/// The attributes that find the master key item.
pub(super) fn attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([("application", "agentctl"), ("kind", "master")])
}

/// The master key as an item of the default collection of the Secret Service
/// (gnome-keyring). Every call opens its own session on the bus; unlocking a
/// locked collection may show a prompt.
#[derive(Debug, Default)]
pub struct SecretServiceKey;

impl SecretServiceKey {
    /// Runs `action` on the unlocked default collection. The session is
    /// encrypted (Diffie-Hellman) so the key does not cross the bus in clear.
    fn with_collection<T>(
        action: impl FnOnce(&Collection<'_>) -> Result<T, Error>,
    ) -> Result<T, AgentError> {
        let service =
            SecretService::connect(EncryptionType::Dh).map_err(|error| unavailable(&error))?;
        let collection = service
            .get_default_collection()
            .map_err(|error| operation_error(&error))?;
        collection
            .ensure_unlocked()
            .map_err(|error| operation_error(&error))?;
        action(&collection).map_err(|error| operation_error(&error))
    }
}

impl KeySource for SecretServiceKey {
    fn load(&self) -> Result<Option<Key>, AgentError> {
        let secret = Self::with_collection(|collection| {
            collection
                .search_items(attributes())?
                .first()
                .map(|item| item.get_secret())
                .transpose()
        })?;
        Ok(secret.map(|bytes| Key::from_bytes(&bytes)).transpose()?)
    }

    fn store(&self, key: &Key) -> Result<(), AgentError> {
        Self::with_collection(|collection| {
            collection
                .create_item(LABEL, attributes(), key.expose(), true, CONTENT_TYPE)
                .map(|_| ())
        })
    }

    fn remove(&self) -> Result<(), AgentError> {
        Self::with_collection(|collection| {
            for item in collection.search_items(attributes())? {
                item.delete()?;
            }
            Ok(())
        })
    }
}

/// Any failure before the keyring is reached means there is no Secret Service
/// in this session.
pub(super) fn unavailable(error: &Error) -> AgentError {
    AgentError::new(
        errors::NO_SECRET_SERVICE,
        format!("cannot reach the Secret Service: {error}; start gnome-keyring in the session"),
    )
}

/// A failure of a call on a reachable keyring: a locked collection or a
/// dismissed unlock prompt is `keys.locked`, the rest is internal.
pub(super) fn operation_error(error: &Error) -> AgentError {
    match error {
        Error::Locked | Error::Prompt | Error::PromptDisconnected => {
            AgentError::new(errors::LOCKED, format!("the keyring stays locked: {error}"))
        }
        Error::Unavailable => unavailable(error),
        other => AgentError::internal(other),
    }
}
