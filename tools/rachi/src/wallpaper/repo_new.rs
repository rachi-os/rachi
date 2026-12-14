//! `rachi wallpaper repo new --blank`: a new GitHub repository of the wallpapers layout, followed at once.

use std::fs;
use std::io::ErrorKind;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use clap::Args;
use rachi_agent::{AgentError, Report};
use rachi_wallpaper::repos::{self, Kind};
use rachi_wallpaper::scaffold::{ScaffoldFile, blank_files};
use rachi_wallpaper::{io_failure, write_text_atomic};
use rachi_wallpaper_net::token::{TokenResolver, guard_write};
use rachi_wallpaper_net::{GhCli, GhRunner};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::repo_add::slug_of;
use super::repo_file::with_added;
use super::repo_user::{merged, shipped, user_paths};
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

/// One step of the plan: `gh` arguments and their short description.
struct Operation {
    arguments: Vec<String>,
    description: String,
}

fn text(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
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

fn execute(runner: &dyn GhRunner, operations: &[Operation]) -> Result<(), AgentError> {
    for operation in operations {
        let output = runner.run(&operation.arguments)?;
        if !output.success() {
            return Err(AgentError::internal(format!(
                "{} failed (code {}): {}",
                operation.description,
                output.code,
                output.stderr.trim()
            )));
        }
    }
    Ok(())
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
    let file = user.wallpaper_repos();
    let current = match fs::read_to_string(&file) {
        Ok(current) => current,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_failure(&file, error)),
    };
    let known = merged(environment, &user)?;
    if known
        .iter()
        .any(|repo| repo.id == id || repo.url.eq_ignore_ascii_case(&slug))
    {
        return Err(AgentError::invalid_input(format!(
            "{slug} or the id {id:?} is already followed; choose another with --id"
        )));
    }
    let changed = with_added(&current, &id, &slug, kind)?;
    repos::merge(shipped(environment)?, repos::parse(&changed)?)?;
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
        write_text_atomic(&file, &changed)?;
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
