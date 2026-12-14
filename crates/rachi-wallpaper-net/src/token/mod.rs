//! The write token of a wallpaper repository: where it comes from and how it stays out of sight.
//!
//! The order is the environment (`GH_TOKEN`, `GITHUB_TOKEN`), the keyring (Secret Service, ADR-0011), then
//! `gh auth token` when `gh` is installed. `RACHI_NO_KEYRING=1` switches the keyring off (the tests of the
//! commands set it, so that they never reach the Secret Service).
//! A token found through `gh` goes into the keyring only when the caller asks. The token is never
//! printed, logged or put into an error message; [`Token`] shows nothing of itself in `Debug`.

mod env;
mod gh;
mod guard;
mod keyring;
mod resolver;

use std::fmt;

use rachi_agent::AgentError;

pub use env::EnvToken;
pub use gh::GhToken;
pub(crate) use gh::locate_gh;
pub use guard::guard_write;
pub use keyring::{NoVault, SERVICE, SecretServiceVault, attributes};
pub use resolver::TokenResolver;

/// A secret string. Only [`Token::expose`] gives the text back.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Token(<hidden>)")
    }
}

/// Something that may know the token of a repository (`owner/name`).
pub trait TokenSource {
    fn find(&self, repo: &str) -> Result<Option<Token>, AgentError>;
}

/// A token source that can also keep a token for later.
pub trait TokenVault: TokenSource {
    fn remember(&self, repo: &str, token: &Token) -> Result<(), AgentError>;
}
