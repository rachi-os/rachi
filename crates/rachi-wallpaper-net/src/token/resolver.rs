use rachi_agent::{AgentError, ids};

use super::{EnvToken, GhToken, NoVault, SecretServiceVault, Token, TokenSource, TokenVault};

/// Set to anything but `0` or empty: the keyring is not used (for the tests of the commands).
const NO_KEYRING_VARIABLE: &str = "RACHI_NO_KEYRING";

/// The chain: the vault first, then the fallback.
pub struct TokenResolver {
    first: Option<Box<dyn TokenSource>>,
    vault: Box<dyn TokenVault>,
    fallback: Option<Box<dyn TokenSource>>,
}

impl TokenResolver {
    pub fn new(vault: Box<dyn TokenVault>, fallback: Option<Box<dyn TokenSource>>) -> Self {
        Self {
            first: None,
            vault,
            fallback,
        }
    }

    /// A source asked before the vault (the environment).
    pub fn with_first(mut self, first: Box<dyn TokenSource>) -> Self {
        self.first = Some(first);
        self
    }

    /// The real chain: environment, keyring (unless `RACHI_NO_KEYRING` is set), `gh auth token`.
    pub fn from_environment() -> Self {
        let keyring_off = std::env::var(NO_KEYRING_VARIABLE)
            .is_ok_and(|value| !matches!(value.as_str(), "" | "0"));
        let vault: Box<dyn TokenVault> = if keyring_off {
            Box::new(NoVault)
        } else {
            Box::new(SecretServiceVault)
        };
        Self::new(vault, Some(Box::new(GhToken::from_env()))).with_first(Box::new(EnvToken))
    }

    /// The token for `repo`, or `auth.required` (exit 3) when there is none. `remember` stores a
    /// token that came from the fallback into the vault. A vault that cannot be read is skipped.
    pub fn resolve(&self, repo: &str, remember: bool) -> Result<Token, AgentError> {
        if let Some(Ok(Some(token))) = self.first.as_ref().map(|first| first.find(repo)) {
            return Ok(token);
        }
        if let Ok(Some(token)) = self.vault.find(repo) {
            return Ok(token);
        }
        let found = match &self.fallback {
            Some(fallback) => fallback.find(repo)?,
            None => None,
        };
        let Some(token) = found else {
            return Err(missing(repo));
        };
        if remember {
            self.vault.remember(repo, &token)?;
        }
        Ok(token)
    }
}

fn missing(repo: &str) -> AgentError {
    AgentError::new(
        ids::AUTH_REQUIRED,
        format!(
            "no write token for {repo}: store one in the keyring or log in with `gh auth login`"
        ),
    )
    .detail("action", format!("write to {repo}"))
}
