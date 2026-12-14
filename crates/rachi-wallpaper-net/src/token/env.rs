use rachi_agent::AgentError;

use super::{Token, TokenSource};

/// The variables of a token in the environment (CI, or a shell that has one), the first that is not empty.
const VARIABLES: [&str; 2] = ["GH_TOKEN", "GITHUB_TOKEN"];

/// The token of the environment, the same for every repository. Never printed.
#[derive(Debug, Default)]
pub struct EnvToken;

impl TokenSource for EnvToken {
    fn find(&self, _repo: &str) -> Result<Option<Token>, AgentError> {
        Ok(VARIABLES
            .iter()
            .filter_map(|variable| std::env::var(variable).ok())
            .find(|value| !value.is_empty())
            .map(Token::new))
    }
}
