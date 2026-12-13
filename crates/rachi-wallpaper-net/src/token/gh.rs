use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use rachi_agent::AgentError;

use super::{Token, TokenSource};

const PROGRAM: &str = "gh";

/// `gh auth token`, run only when `gh` is found on the search path. Its output is read, never shown:
/// a `gh` that fails or is logged out simply has no token.
pub struct GhToken {
    search_path: OsString,
}

impl GhToken {
    /// Searches the `PATH` of this process.
    pub fn from_env() -> Self {
        Self::in_path(std::env::var_os("PATH").unwrap_or_default())
    }

    /// Searches the given `PATH`-style list of directories (tests point it at a fake `gh`).
    pub fn in_path(search_path: OsString) -> Self {
        Self { search_path }
    }

    fn program(&self) -> Option<PathBuf> {
        locate_gh(&self.search_path)
    }
}

/// The `gh` program in a `PATH`-style list of directories.
pub(crate) fn locate_gh(search_path: &OsString) -> Option<PathBuf> {
    std::env::split_paths(search_path)
        .map(|directory| directory.join(PROGRAM))
        .find(|candidate| candidate.is_file())
}

impl TokenSource for GhToken {
    fn find(&self, _repo: &str) -> Result<Option<Token>, AgentError> {
        let Some(program) = self.program() else {
            return Ok(None);
        };
        let output = Command::new(program)
            .args(["auth", "token"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|error| AgentError::internal(format!("cannot run gh: {}", error.kind())))?;
        if !output.status.success() {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let value = text.trim();
        Ok((!value.is_empty()).then(|| Token::new(value.to_owned())))
    }
}
