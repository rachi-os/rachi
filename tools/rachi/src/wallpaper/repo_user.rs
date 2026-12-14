//! Where the user's repositories live: the files of `repos.toml` and the merged list, shared by `repo list|add|remove`.

use rachi_agent::AgentError;
use rachi_paths::UserPaths;
use rachi_wallpaper::repos::{self, Repo};

use crate::Environment;
use crate::config::home_in_user_database;

pub fn user_paths(environment: &Environment) -> Result<UserPaths, AgentError> {
    UserPaths::from_env_or_home(|| home_in_user_database(environment)).ok_or_else(|| {
        AgentError::internal("neither HOME nor XDG_CONFIG_HOME says where the user's files are")
    })
}

/// The package's (or built-in) list with the user's file merged over it.
pub fn merged(environment: &Environment, user: &UserPaths) -> Result<Vec<Repo>, AgentError> {
    repos::load(
        &environment.system.wallpaper_repos_default(),
        &user.wallpaper_repos(),
    )
}

/// The list the package ships alone, without the user's file.
pub fn shipped(environment: &Environment) -> Result<Vec<Repo>, AgentError> {
    repos::load_shipped(&environment.system.wallpaper_repos_default())
}

/// The followed repository with this id; an unknown one is `input.invalid`.
pub fn find_repo<'a>(followed: &'a [Repo], id: &str) -> Result<&'a Repo, AgentError> {
    followed.iter().find(|repo| repo.id == id).ok_or_else(|| {
        AgentError::invalid_input(format!(
            "no repository with the id {id:?}; `repo list` shows them"
        ))
    })
}
