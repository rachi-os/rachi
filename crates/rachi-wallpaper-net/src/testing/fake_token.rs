use std::sync::{Arc, Mutex};

use rachi_agent::AgentError;

use crate::token::{Token, TokenSource, TokenVault};

/// A token source with a fixed answer.
pub struct FakeTokenSource {
    token: Option<String>,
}

impl FakeTokenSource {
    pub fn with(token: &str) -> Self {
        Self {
            token: Some(token.to_owned()),
        }
    }

    pub fn empty() -> Self {
        Self { token: None }
    }
}

impl TokenSource for FakeTokenSource {
    fn find(&self, _repo: &str) -> Result<Option<Token>, AgentError> {
        Ok(self.token.clone().map(Token::new))
    }
}

type Remembered = Arc<Mutex<Vec<(String, String)>>>;

/// An in-memory Secret Service: holds tokens per repository and records what was remembered.
pub struct FakeTokenVault {
    held: Mutex<Vec<(String, String)>>,
    remembered: Remembered,
}

impl FakeTokenVault {
    pub fn empty() -> Self {
        Self {
            held: Mutex::new(Vec::new()),
            remembered: Remembered::default(),
        }
    }

    pub fn with(repo: &str, token: &str) -> Self {
        let vault = Self::empty();
        vault
            .held
            .lock()
            .expect("held")
            .push((repo.to_owned(), token.to_owned()));
        vault
    }

    /// The `(repo, token)` pairs passed to `remember`; stays readable after the vault moved away.
    pub fn remembered_handle(&self) -> Remembered {
        self.remembered.clone()
    }
}

impl TokenSource for FakeTokenVault {
    fn find(&self, repo: &str) -> Result<Option<Token>, AgentError> {
        let held = self.held.lock().expect("held");
        Ok(held
            .iter()
            .find(|(name, _)| name == repo)
            .map(|(_, token)| Token::new(token.clone())))
    }
}

impl TokenVault for FakeTokenVault {
    fn remember(&self, repo: &str, token: &Token) -> Result<(), AgentError> {
        let entry = (repo.to_owned(), token.expose().to_owned());
        self.held.lock().expect("held").push(entry.clone());
        self.remembered.lock().expect("remembered").push(entry);
        Ok(())
    }
}
