use std::collections::HashMap;

use rachi_agent::AgentError;
use secret_service::blocking::{Collection, SecretService};
use secret_service::{EncryptionType, Error};

use super::{Token, TokenSource, TokenVault};

pub const SERVICE: &str = "rachi-wallpapers";
const LABEL: &str = "rachi wallpapers write token";
const CONTENT_TYPE: &str = "text/plain";

/// The attributes that find the token of `repo` (`owner/name`).
pub fn attributes(repo: &str) -> HashMap<&str, &str> {
    HashMap::from([("service", SERVICE), ("repo", repo)])
}

/// The token as an item of the default collection of the Secret Service (gnome-keyring, ADR-0011).
/// Every call opens its own encrypted session on the bus; unlocking may show a prompt.
#[derive(Debug, Default)]
pub struct SecretServiceVault;

impl SecretServiceVault {
    fn with_collection<T>(
        action: impl FnOnce(&Collection<'_>) -> Result<T, Error>,
    ) -> Result<T, AgentError> {
        let service = SecretService::connect(EncryptionType::Dh).map_err(describe)?;
        let collection = service.get_default_collection().map_err(describe)?;
        collection.ensure_unlocked().map_err(describe)?;
        action(&collection).map_err(describe)
    }
}

impl TokenSource for SecretServiceVault {
    fn find(&self, repo: &str) -> Result<Option<Token>, AgentError> {
        let secret = Self::with_collection(|collection| {
            collection
                .search_items(attributes(repo))?
                .first()
                .map(|item| item.get_secret())
                .transpose()
        })?;
        Ok(secret
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(Token::new))
    }
}

impl TokenVault for SecretServiceVault {
    fn remember(&self, repo: &str, token: &Token) -> Result<(), AgentError> {
        Self::with_collection(|collection| {
            collection
                .create_item(
                    LABEL,
                    attributes(repo),
                    token.expose().as_bytes(),
                    true,
                    CONTENT_TYPE,
                )
                .map(|_| ())
        })
    }
}

fn describe(error: Error) -> AgentError {
    AgentError::internal(format!("the Secret Service refused the call: {error}"))
}

/// A keyring that is switched off: finds nothing and keeps nothing.
#[derive(Debug, Default)]
pub struct NoVault;

impl TokenSource for NoVault {
    fn find(&self, _repo: &str) -> Result<Option<Token>, AgentError> {
        Ok(None)
    }
}

impl TokenVault for NoVault {
    fn remember(&self, _repo: &str, _token: &Token) -> Result<(), AgentError> {
        Ok(())
    }
}
