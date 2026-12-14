//! `rachi wallpaper repo add`: follow another repository of the same layout.

use std::fs;
use std::io::ErrorKind;

use clap::Args;
use rachi_agent::{AgentError, Report};
use rachi_wallpaper::catalog::check_catalog;
use rachi_wallpaper::repos::{self, Kind};
use rachi_wallpaper::{io_failure, write_text_atomic};
use rachi_wallpaper_net::token::{TokenResolver, guard_write};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::network;
use super::repo_file::with_added;
use super::repo_user::{merged, shipped, user_paths};
use crate::Environment;

#[derive(Args)]
pub struct Add {
    /// `owner/name` or `https://github.com/owner/name`
    repository: String,
    /// Short name of the repository here; by default its name, lower-cased
    #[arg(long)]
    id: Option<String>,
    /// A private repository: needs a GitHub token (`auth.required` without one)
    #[arg(long)]
    private: bool,
    /// Check the repository and say what would be written, change nothing
    #[arg(long)]
    dry_run: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AddReport {
    pub id: String,
    /// `owner/name`
    pub url: String,
    pub kind: String,
    /// `false` when the repository was already followed or with `--dry-run`
    pub added: bool,
    pub dry_run: bool,
}

/// `owner/name` out of `owner/name` or a GitHub address.
pub(super) fn slug_of(text: &str) -> Result<String, AgentError> {
    let trimmed = text.trim().trim_end_matches('/');
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    let path = ["https://", "http://"]
        .iter()
        .find_map(|scheme| trimmed.strip_prefix(scheme))
        .map_or(Some(trimmed), |rest| rest.strip_prefix("github.com/"))
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed);
    let mut parts = path.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(name), None) if !owner.is_empty() && !name.is_empty() => {
            Ok(format!("{owner}/{name}"))
        }
        _ => Err(AgentError::invalid_input(format!(
            "{text:?} is not owner/name or a github.com address"
        ))),
    }
}

pub fn run(arguments: &Add, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let slug = slug_of(&arguments.repository)?;
    let name = slug.rsplit('/').next().unwrap_or_default().to_lowercase();
    let id = arguments.id.clone().unwrap_or(name);
    let kind = if arguments.private {
        Kind::Private
    } else {
        Kind::Public
    };
    let user = user_paths(environment)?;
    let file = user.wallpaper_repos();
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_failure(&file, error)),
    };
    let mut report = AddReport {
        id: id.clone(),
        url: slug.clone(),
        kind: kind_text(kind).to_owned(),
        added: false,
        dry_run: arguments.dry_run,
    };
    let known = merged(environment, &user)?;
    if let Some(same) = known
        .iter()
        .find(|repo| repo.url.eq_ignore_ascii_case(&slug))
    {
        report.id.clone_from(&same.id);
        return done(report, "already followed");
    }
    if known.iter().any(|repo| repo.id == id) {
        return Err(AgentError::invalid_input(format!(
            "the id {id:?} follows another repository; choose one with --id"
        )));
    }
    let changed = with_added(&text, &id, &slug, kind)?;
    repos::merge(shipped(environment)?, repos::parse(&changed)?)?;
    let token = if arguments.private && !arguments.dry_run {
        guard_write(&TokenResolver::from_environment(), &slug, false)?
            .map(|token| token.expose().to_owned())
    } else {
        network::env_token().map(|token| token.expose().to_owned())
    };
    check_layout(&slug, token)?;
    if !arguments.dry_run {
        write_text_atomic(&file, &changed)?;
        report.added = true;
    }
    done(
        report,
        if arguments.dry_run {
            "valid, not written"
        } else {
            "added"
        },
    )
}

fn check_layout(slug: &str, token: Option<String>) -> Result<(), AgentError> {
    let releases = network::open_repo(slug, token);
    let catalog = releases.latest_catalog()?.ok_or_else(|| {
        AgentError::invalid_input(format!(
            "{slug} has no set release with a catalog.json: not a wallpapers repository"
        ))
    })?;
    check_catalog(&catalog).map_err(|reason| {
        AgentError::invalid_input(format!("{slug} is not of the wallpapers layout: {reason}"))
    })
}

fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Public => "public",
        Kind::Private => "private",
    }
}

fn done(report: AddReport, note: &str) -> Result<Report<Value>, AgentError> {
    let text = format!("{} {} ({}): {note}", report.id, report.url, report.kind);
    let data = serde_json::to_value(report).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}
