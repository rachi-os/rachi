//! The `gh` command line, the only writer to GitHub. It is reached through [`GhRunner`] so that tests
//! run a fake and never the real program.
//!
//! The token goes to `gh` as `GH_TOKEN` in the environment of the child process only: it is never set in
//! our own environment, never put on a command line and never shown (a copy of it in `gh`'s answer is
//! replaced before the answer is used in a message).

use std::ffi::OsString;
use std::process::{Command, Stdio};

use rachi_agent::AgentError;

use crate::token::{Token, locate_gh};

const TOKEN_VARIABLE: &str = "GH_TOKEN";
const HIDDEN: &str = "<hidden>";

/// What a `gh` run answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GhOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl GhOutput {
    pub fn success(&self) -> bool {
        self.code == 0
    }
}

/// Runs `gh` with these arguments. `Err` is for a `gh` that cannot be started; a `gh` that ran and failed is
/// an `Ok` with a non-zero code.
pub trait GhRunner {
    fn run(&self, arguments: &[String]) -> Result<GhOutput, AgentError>;
}

/// The real `gh`, found in a `PATH`-style list of directories, run with the token of the maintainer.
pub struct GhCli {
    search_path: OsString,
    token: Token,
}

impl GhCli {
    /// Searches the `PATH` of this process.
    pub fn from_env(token: Token) -> Self {
        Self::in_path(std::env::var_os("PATH").unwrap_or_default(), token)
    }

    /// Searches the given list of directories (tests point it at a fake `gh`).
    pub fn in_path(search_path: OsString, token: Token) -> Self {
        Self { search_path, token }
    }
}

impl GhRunner for GhCli {
    fn run(&self, arguments: &[String]) -> Result<GhOutput, AgentError> {
        let program = locate_gh(&self.search_path)
            .ok_or_else(|| AgentError::internal("gh is not installed (not found in PATH)"))?;
        let output = Command::new(program)
            .args(arguments)
            .env(TOKEN_VARIABLE, self.token.expose())
            .stdin(Stdio::null())
            .output()
            .map_err(|error| AgentError::internal(format!("cannot run gh: {}", error.kind())))?;
        let hide =
            |bytes: &[u8]| String::from_utf8_lossy(bytes).replace(self.token.expose(), HIDDEN);
        Ok(GhOutput {
            code: output.status.code().unwrap_or(-1),
            stdout: hide(&output.stdout),
            stderr: hide(&output.stderr),
        })
    }
}
