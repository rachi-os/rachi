//! `niri validate` on the files the client generated.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rachi_agent::AgentError;
use rachi_wm::bridge::protocol::ValidateConfigParams;
use rachi_wm::{Issue, IssueLevel};

type Result<T> = std::result::Result<T, AgentError>;

/// Names the niri program; overrides the name looked up on the `PATH`.
pub const NIRI_PROGRAM_ENV: &str = "RACHI_NIRI";
const NIRI_PROGRAM: &str = "niri";

/// `$RACHI_NIRI`, else `niri` by name.
pub fn niri_program() -> PathBuf {
    std::env::var_os(NIRI_PROGRAM_ENV)
        .filter(|value| !value.is_empty())
        .map_or_else(|| PathBuf::from(NIRI_PROGRAM), PathBuf::from)
}

/// Writes the files to a directory of their own, runs
/// `<niri> validate -c <directory>/<entry>` and removes the directory.
/// Exit 0 is no issues; any other exit is one error with what niri printed.
/// A program that cannot be started is an internal error, not an issue.
pub fn run(niri: &Path, params: &ValidateConfigParams) -> Result<Vec<Issue>> {
    let directory = tempfile::tempdir().map_err(AgentError::internal)?;
    for (name, text) in &params.files {
        fs::write(directory.path().join(plain_name(name)?), text).map_err(AgentError::internal)?;
    }
    let entry = directory.path().join(plain_name(&params.entry)?);
    let output = Command::new(niri)
        .args(["validate", "-c"])
        .arg(&entry)
        .output()
        .map_err(|cause| {
            AgentError::internal(format!("{} cannot be started: {cause}", niri.display()))
        })?;
    if output.status.success() {
        return Ok(Vec::new());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let said = if said.trim().is_empty() {
        String::from_utf8_lossy(&output.stdout)
    } else {
        said
    };
    Ok(vec![Issue {
        level: IssueLevel::Error,
        message: said.trim().to_owned(),
    }])
}

/// A file name without a directory: nothing is written outside the directory.
fn plain_name(name: &str) -> Result<&Path> {
    let path = Path::new(name);
    match path.file_name() {
        Some(file) if file == path.as_os_str() => Ok(path),
        _ => Err(AgentError::invalid_input(format!(
            "{name:?} is not a plain file name"
        ))),
    }
}
