//! `rachi wallpaper repo sync`: the sets, previews and (on request) originals of the followed repositories.

use clap::Args;
use rachi_agent::{AgentError, Report};
use rachi_paths::UserPaths;
use rachi_wallpaper::repos::{Kind, Repo};
use rachi_wallpaper_net::sync::{Places, SyncOptions, SyncOutcome, sync_repo};
use rachi_wallpaper_net::token::TokenResolver;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::network;
use super::repo_user::{merged, user_paths};
use crate::Environment;

#[derive(Args)]
pub struct Sync {
    /// The `id` of one repository, as `repo list` shows it; by default every enabled one
    id: Option<String>,
    /// The sets to take (`set-YYYY.MM`); by default the newest of each repository
    #[arg(long = "sets", value_name = "SET", num_args = 1..)]
    sets: Vec<String>,
    /// Also download the originals, not only the screen previews
    #[arg(long)]
    originals: bool,
    /// List what would be downloaded and write nothing
    #[arg(long)]
    dry_run: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RepoSync {
    pub id: String,
    /// The sets whose files were written (or would be)
    pub sets: Vec<String>,
    /// Screen previews downloaded
    pub previews: usize,
    /// Originals downloaded
    pub originals: usize,
    /// Files already on this machine, from this or another repository
    pub present: usize,
    /// Files neither the mirror nor the source holds
    pub missing: usize,
    /// Files whose sha256 differed and were thrown away
    pub hash_mismatches: usize,
    /// With `--dry-run`: the files that would be downloaded
    pub would_download: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SyncReport {
    pub dry_run: bool,
    pub repos: Vec<RepoSync>,
}

pub fn run(arguments: &Sync, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user = user_paths(environment)?;
    let followed = merged(environment, &user)?;
    let chosen = chosen(&followed, arguments.id.as_deref())?;
    let options = SyncOptions {
        sets: arguments.sets.clone(),
        originals: arguments.originals,
        dry_run: arguments.dry_run,
    };
    let resolver = TokenResolver::from_environment();
    let mut repos = Vec::new();
    let mut first_mismatch = None;
    for repo in chosen {
        let outcome = sync_one(repo, &user, &resolver, &options)?;
        let mismatches = outcome.mismatches.len();
        repos.push(row(repo, &outcome, mismatches));
        first_mismatch = first_mismatch.or_else(|| outcome.mismatches.into_iter().next());
    }
    if let Some(error) = first_mismatch {
        return Err(error);
    }
    let text = text_of(&repos);
    let data = serde_json::to_value(SyncReport {
        dry_run: arguments.dry_run,
        repos,
    })
    .map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

fn chosen<'a>(followed: &'a [Repo], id: Option<&str>) -> Result<Vec<&'a Repo>, AgentError> {
    let Some(id) = id else {
        return Ok(followed.iter().filter(|repo| repo.enabled).collect());
    };
    followed
        .iter()
        .find(|repo| repo.id == id)
        .map(|repo| vec![repo])
        .ok_or_else(|| {
            AgentError::invalid_input(format!(
                "no repository with the id {id:?}; `repo list` shows them"
            ))
        })
}

fn sync_one(
    repo: &Repo,
    user: &UserPaths,
    resolver: &TokenResolver,
    options: &SyncOptions,
) -> Result<SyncOutcome, AgentError> {
    let token = match repo.kind {
        Kind::Private => Some(resolver.resolve(&repo.url, false)?.expose().to_owned()),
        Kind::Public => network::env_token().map(|token| token.expose().to_owned()),
    };
    let (source, mirror) = network::open_sync(&repo.url, repo.mirror.as_deref(), token.as_deref());
    let places = Places {
        sets_dir: user.wallpaper_repo_sets(&repo.id),
        objects_dir: user.wallpaper_objects(),
        previews_dir: user.wallpaper_previews(),
    };
    sync_repo(&source, mirror.as_ref(), &places, options)
}

fn row(repo: &Repo, outcome: &SyncOutcome, hash_mismatches: usize) -> RepoSync {
    RepoSync {
        id: repo.id.clone(),
        sets: outcome.sets.clone(),
        previews: outcome.previews,
        originals: outcome.originals,
        present: outcome.present,
        missing: outcome.missing,
        hash_mismatches,
        would_download: outcome.would_download.clone(),
    }
}

fn text_of(repos: &[RepoSync]) -> String {
    repos
        .iter()
        .map(|repo| {
            format!(
                "{} sets={} previews={} originals={} present={} missing={} would_download={}",
                repo.id,
                repo.sets.join(","),
                repo.previews,
                repo.originals,
                repo.present,
                repo.missing,
                repo.would_download.len(),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
