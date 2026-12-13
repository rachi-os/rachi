//! Where Claude Code keeps its login, as a pure function of an environment
//! map and the home directory, so tests never touch the real ones.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The two files Claude Code keeps its login in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaudePaths {
    /// `.credentials.json`: the OAuth tokens, 0600.
    pub credentials: PathBuf,
    /// `.claude.json`: settings, projects and the signed-in account.
    pub claude_json: PathBuf,
}

impl ClaudePaths {
    /// Without `CLAUDE_CONFIG_DIR`: `<home>/.claude/.credentials.json` and
    /// `<home>/.claude.json`. With it, Claude Code keeps `.claude.json` inside
    /// that directory too, next to the credentials.
    pub fn from_env(env: &HashMap<String, String>, home: &Path) -> Self {
        let override_dir = env
            .get("CLAUDE_CONFIG_DIR")
            .filter(|text| !text.is_empty())
            .map(PathBuf::from);
        match override_dir {
            Some(directory) => Self {
                credentials: directory.join(".credentials.json"),
                claude_json: directory.join(".claude.json"),
            },
            None => Self {
                credentials: home.join(".claude/.credentials.json"),
                claude_json: home.join(".claude.json"),
            },
        }
    }
}
