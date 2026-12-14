//! `rachi wallpaper repo new --blank`: a new GitHub repository of the wallpapers layout, followed at once.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use clap::Args;
use rachi_agent::{AgentError, Report};
use rachi_wallpaper::repos::Kind;
use rachi_wallpaper::scaffold::{ScaffoldFile, blank_files};
use rachi_wallpaper_net::GhCli;
use rachi_wallpaper_net::token::{TokenResolver, guard_write};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::gh_plan::{Operation, execute, text};
use super::repo_add::slug_of;
use super::repo_follow;
use super::repo_user::user_paths;
use crate::Environment;

#[derive(Args)]
pub struct New {
    /// `owner/name` of the repository to create
    repository: String,
    /// Start from nothing: an empty sources list, a `wall.toml` of this repository only, a README and the CI
    #[arg(long)]
    blank: bool,
    /// Short name of the repository here; by default its name, lower-cased
    #[arg(long)]
    id: Option<String>,
    /// Create a private repository
    #[arg(long)]
    private: bool,
    /// Say what would be done, change nothing (no token needed)
    #[arg(long)]
    dry_run: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct NewReport {
    /// `owner/name`
    pub repository: String,
    /// The id it is followed under
    pub id: String,
    pub private: bool,
    /// The `gh` calls, in order (the files are pushed as base64 `content`)
    pub operations: Vec<String>,
    /// `true` once the repository is created and in `repos.toml`; `false` with `--dry-run`
    pub added: bool,
    pub dry_run: bool,
}

fn create(slug: &str, private: bool) -> Operation {
    let visibility = if private { "--private" } else { "--public" };
    Operation {
        arguments: text(&["repo", "create", slug, visibility]),
        description: format!("gh repo create {slug} {visibility}"),
    }
}

fn push(slug: &str, file: &ScaffoldFile) -> Operation {
    let endpoint = format!("repos/{slug}/contents/{}", file.path);
    let message = format!("message=Add {}", file.path);
    let content = format!("content={}", STANDARD.encode(&file.content));
    Operation {
        description: format!("gh api --method PUT {endpoint}"),
        arguments: vec![
            "api".to_owned(),
            "--method".to_owned(),
            "PUT".to_owned(),
            endpoint,
            "-f".to_owned(),
            message,
            "-f".to_owned(),
            content,
        ],
    }
}

/// Create the repository, then push the files of a blank one. No release.
fn plan(slug: &str, private: bool) -> Vec<Operation> {
    std::iter::once(create(slug, private))
        .chain(
            blank_files(slug, private)
                .iter()
                .map(|file| push(slug, file)),
        )
        .collect()
}

pub fn run(arguments: &New, environment: &Environment) -> Result<Report<Value>, AgentError> {
    if !arguments.blank {
        return Err(AgentError::invalid_input(
            "repo new needs --blank; a copy of a followed repository is `repo copy`",
        ));
    }
    let slug = slug_of(&arguments.repository)?;
    let id = arguments
        .id
        .clone()
        .unwrap_or_else(|| slug.rsplit('/').next().unwrap_or_default().to_lowercase());
    let kind = if arguments.private {
        Kind::Private
    } else {
        Kind::Public
    };
    let user = user_paths(environment)?;
    let follow = repo_follow::prepare(environment, &user, &id, &slug, kind)?;
    let operations = plan(&slug, arguments.private);
    let mut report = NewReport {
        repository: slug.clone(),
        id,
        private: arguments.private,
        operations: operations
            .iter()
            .map(|operation| operation.description.clone())
            .collect(),
        added: false,
        dry_run: arguments.dry_run,
    };
    if let Some(token) = guard_write(&TokenResolver::from_environment(), &slug, arguments.dry_run)?
    {
        execute(&GhCli::from_env(token), &operations)?;
        follow.write()?;
        report.added = true;
    }
    let summary = if report.added {
        "created and followed"
    } else {
        "plan only, nothing done"
    };
    let lines: Vec<String> =
        std::iter::once(format!("{} ({}): {summary}", report.repository, report.id))
            .chain(report.operations.iter().map(|line| format!("  {line}")))
            .collect();
    let data = serde_json::to_value(&report).map_err(AgentError::internal)?;
    Ok(Report::ok(data, lines.join("\n")))
}
