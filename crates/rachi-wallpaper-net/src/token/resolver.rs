use rachi_agent::{AgentError, ids};

use super::{Token, TokenSource, TokenVault};

/// The chain: the vault first, then the fallback.
pub struct TokenResolver {
    vault: Box<dyn TokenVault>,
    fallback: Option<Box<dyn TokenSource>>,
}

impl TokenResolver {
    pub fn new(vault: Box<dyn TokenVault>, fallback: Option<Box<dyn TokenSource>>) -> Self {
        Self { vault, fallback }
    }

    /// The token for `repo`, or `auth.required` (exit 3) when there is none. `remember` stores a
    /// token that came from the fallback into the vault. A vault that cannot be read is skipped.
    pub fn resolve(&self, repo: &str, remember: bool) -> Result<Token, AgentError> {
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
