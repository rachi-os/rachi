use rachi_agent::AgentError;

use super::{Token, TokenResolver};

/// The guard of every command that writes to a repository (`owner/name`): called before the first write.
/// A dry run gets no token and never asks for one (the keyring is not touched); a real run gets the
/// token or `auth.required` (exit 3) with nothing changed.
pub fn guard_write(
    resolver: &TokenResolver,
    repo: &str,
    dry_run: bool,
) -> Result<Option<Token>, AgentError> {
    if dry_run {
        return Ok(None);
    }
    resolver.resolve(repo, false).map(Some)
}
