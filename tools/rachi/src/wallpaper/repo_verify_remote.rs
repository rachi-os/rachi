//! `rachi wallpaper repo verify <id>` without a clone: the releases check on a registered repository's
//! newest published set, through the GitHub read client. The checker is the one of the clone mode.

use rachi_agent::{AgentError, Report};
use rachi_wallpaper::run_catalog;
use rachi_wallpaper_net::token::TokenResolver;
use serde_json::Value;

use super::network;
use super::repo::finish;
use super::repo_user::{find_repo, merged, user_paths};
use crate::Environment;

pub fn run(
    id: &str,
    clone_only: Vec<&'static str>,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    if !clone_only.is_empty() {
        return Err(AgentError::invalid_input(format!(
            "{} needs a clone: add --clone <dir>",
            clone_only.join(", ")
        )));
    }
    let user = user_paths(environment)?;
    let followed = merged(environment, &user)?;
    let repo = find_repo(&followed, id)?;
    let token = network::read_token(repo, &TokenResolver::from_environment())?;
    let (reader, _) = network::open_sync(&repo.url, None, token.as_deref());
    let tag = reader
        .latest_set_tag()?
        .ok_or_else(|| AgentError::invalid_input("the repository has no set release"))?;
    let catalog = reader
        .catalog(&tag)?
        .ok_or_else(|| AgentError::invalid_input(format!("{tag} has no catalog.json")))?;
    let report = run_catalog(&catalog, &reader)?;
    finish(&report, &repo.url)
}
