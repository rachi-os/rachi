//! `rachi wallpaper repo list`: the followed repositories with what is already on this machine; no network.

use rachi_agent::{AgentError, Report};
use rachi_paths::UserPaths;
use rachi_wallpaper::local_share::local_share;
use rachi_wallpaper::repos::{self, Kind, Repo};
use rachi_wallpaper_net::token::TokenResolver;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::Environment;
use crate::config::home_in_user_database;

/// Whether the token of a private repository resolves; the token itself is never shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Auth {
    Ok,
    Missing,
    #[serde(rename = "n/a")]
    NotApplicable,
}

impl Auth {
    fn text(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Missing => "missing",
            Self::NotApplicable => "n/a",
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RepoRow {
    pub id: String,
    /// `owner/name`
    pub url: String,
    pub kind: String,
    pub enabled: bool,
    pub mirror: Option<String>,
    /// Sets found in the local store
    pub sets: usize,
    /// Distinct pictures of those sets
    pub images: usize,
    /// Of those, the ones downloaded
    pub downloaded: usize,
    /// `downloaded / images`, 0 without pictures
    pub downloaded_share: f64,
    pub auth: Auth,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RepoList {
    pub repos: Vec<RepoRow>,
}

pub fn run(environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user =
        UserPaths::from_env_or_home(|| home_in_user_database(environment)).ok_or_else(|| {
            AgentError::internal("neither HOME nor XDG_CONFIG_HOME says where the user's files are")
        })?;
    let repos = repos::load(
        &environment.system.wallpaper_repos_default(),
        &user.wallpaper_repos(),
    )?;
    let resolver = TokenResolver::from_environment();
    let rows: Vec<RepoRow> = repos
        .iter()
        .map(|repo| row(repo, &user, &resolver))
        .collect();
    let text = text_of(&rows);
    let data = serde_json::to_value(RepoList { repos: rows }).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

fn row(repo: &Repo, user: &UserPaths, resolver: &TokenResolver) -> RepoRow {
    let share = local_share(
        &user.wallpaper_repo_sets(&repo.id),
        &user.wallpaper_objects(),
    );
    RepoRow {
        id: repo.id.clone(),
        url: repo.url.clone(),
        kind: kind_text(repo.kind).to_owned(),
        enabled: repo.enabled,
        mirror: repo.mirror.clone(),
        sets: share.sets,
        images: share.images,
        downloaded: share.downloaded,
        downloaded_share: share.fraction(),
        auth: auth_of(repo, resolver),
    }
}

fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Public => "public",
        Kind::Private => "private",
    }
}

fn auth_of(repo: &Repo, resolver: &TokenResolver) -> Auth {
    match repo.kind {
        Kind::Public => Auth::NotApplicable,
        Kind::Private if resolver.resolve(&repo.url, false).is_ok() => Auth::Ok,
        Kind::Private => Auth::Missing,
    }
}

fn text_of(rows: &[RepoRow]) -> String {
    rows.iter()
        .map(|row| {
            format!(
                "{} {} {} {} sets={} downloaded={}/{} auth={}",
                row.id,
                row.url,
                row.kind,
                if row.enabled { "enabled" } else { "disabled" },
                row.sets,
                row.downloaded,
                row.images,
                row.auth.text(),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
