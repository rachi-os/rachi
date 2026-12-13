//! Names that end up in file paths and in the AAD, so they are checked once,
//! here, before anything touches the disk.

use std::fmt;

use rachi_agent::AgentError;

const MAX_NAME_LEN: usize = 32;

/// A provider id: lowercase letters, digits and `-`, not empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProviderId(String);

impl ProviderId {
    pub fn new(text: &str) -> Result<ProviderId, AgentError> {
        let valid = !text.is_empty()
            && !text.starts_with('-')
            && text.chars().all(|symbol| {
                symbol.is_ascii_lowercase() || symbol.is_ascii_digit() || symbol == '-'
            });
        if !valid {
            return Err(AgentError::invalid_input(
                "provider id: lowercase latin letters, digits and -",
            )
            .detail("argument", "provider")
            .detail("value", text)
            .detail("expected", "^[a-z0-9][a-z0-9-]*$"));
        }
        Ok(ProviderId(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// An account: provider id and name. `^[a-z0-9][a-z0-9._-]{0,31}$`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AccountId {
    provider: ProviderId,
    name: String,
}

impl AccountId {
    pub fn new(provider: &str, name: &str) -> Result<AccountId, AgentError> {
        Ok(AccountId {
            provider: ProviderId::new(provider)?,
            name: check_name(name)?,
        })
    }

    pub fn provider(&self) -> &str {
        self.provider.as_str()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The same provider under another name.
    pub fn with_name(&self, name: &str) -> Result<AccountId, AgentError> {
        Ok(AccountId {
            provider: self.provider.clone(),
            name: check_name(name)?,
        })
    }

    /// The associated data of the blob: `<provider>/<name>`.
    pub(crate) fn aad(&self) -> String {
        format!("{}/{}", self.provider, self.name)
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.provider, self.name)
    }
}

fn check_name(name: &str) -> Result<String, AgentError> {
    let mut symbols = name.chars();
    let first_ok = symbols
        .next()
        .is_some_and(|symbol| symbol.is_ascii_lowercase() || symbol.is_ascii_digit());
    let rest_ok = symbols.all(|symbol| {
        symbol.is_ascii_lowercase() || symbol.is_ascii_digit() || matches!(symbol, '.' | '_' | '-')
    });
    if first_ok && rest_ok && name.len() <= MAX_NAME_LEN {
        return Ok(name.to_owned());
    }
    Err(AgentError::invalid_input(
        "account name: 1-32 chars, lowercase latin letters, digits, . _ -",
    )
    .detail("argument", "name")
    .detail("value", name)
    .detail("expected", "^[a-z0-9][a-z0-9._-]{0,31}$"))
}
