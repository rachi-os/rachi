//! Following a repository the command has just created: the check before any write and the `repos.toml` write after.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use rachi_agent::AgentError;
use rachi_paths::UserPaths;
use rachi_wallpaper::repos::{self, Kind};
use rachi_wallpaper::{io_failure, write_text_atomic};

use super::repo_file::with_added;
use super::repo_user::{merged, shipped};
use crate::Environment;

/// The user's `repos.toml` with the new block, checked; written only by [`Follow::write`].
pub struct Follow {
    file: PathBuf,
    changed: String,
}

/// `id` or `slug` already followed, or a block `repo list` would refuse, is `input.invalid` here, before the
/// caller creates anything.
pub fn prepare(
    environment: &Environment,
    user: &UserPaths,
    id: &str,
    slug: &str,
    kind: Kind,
) -> Result<Follow, AgentError> {
    let file = user.wallpaper_repos();
    let current = match fs::read_to_string(&file) {
        Ok(current) => current,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_failure(&file, error)),
    };
    let known = merged(environment, user)?;
    if known
        .iter()
        .any(|repo| repo.id == id || repo.url.eq_ignore_ascii_case(slug))
    {
        return Err(AgentError::invalid_input(format!(
            "{slug} or the id {id:?} is already followed (`repo list` shows them)"
        )));
    }
    let changed = with_added(&current, id, slug, kind)?;
    repos::merge(shipped(environment)?, repos::parse(&changed)?)?;
    Ok(Follow { file, changed })
}

impl Follow {
    pub fn write(&self) -> Result<(), AgentError> {
        write_text_atomic(&self.file, &self.changed)
    }
}
