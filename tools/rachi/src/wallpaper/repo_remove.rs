//! `rachi wallpaper repo remove`: stop following a repository; its objects stay unless `--purge`.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use clap::Args;
use rachi_agent::{AgentError, Report};
use rachi_paths::UserPaths;
use rachi_wallpaper::local_share::objects_only_this_repo_refers_to;
use rachi_wallpaper::{io_failure, write_text_atomic};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::repo_file::{with_disabled, without};
use super::repo_user::{merged, shipped, user_paths};
use crate::Environment;

#[derive(Args)]
pub struct Remove {
    /// The `id` of the repository, as `repo list` shows it
    id: String,
    /// Also delete the downloaded originals no other repository's sets refer to, and this repository's set files
    #[arg(long)]
    purge: bool,
    /// Say what would change, change nothing
    #[arg(long)]
    dry_run: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RemoveReport {
    pub id: String,
    /// `disabled` (a repository the package ships stays in the list), `removed` or `unchanged`
    pub action: String,
    /// The sha256 of the originals `--purge` deletes (or would)
    pub purged: Vec<String>,
    pub dry_run: bool,
}

pub fn run(arguments: &Remove, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user = user_paths(environment)?;
    let followed = merged(environment, &user)?;
    let Some(repo) = followed.iter().find(|repo| repo.id == arguments.id) else {
        return Err(AgentError::invalid_input(format!(
            "no repository with the id {:?}; `repo list` shows them",
            arguments.id
        )));
    };
    let file = user.wallpaper_repos();
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_failure(&file, error)),
    };
    let shipped_here = shipped(environment)?
        .iter()
        .any(|known| known.id == repo.id);
    let (action, changed) = if shipped_here && !repo.enabled {
        ("unchanged", None)
    } else if shipped_here {
        ("disabled", Some(with_disabled(&text, &repo.id)?))
    } else {
        ("removed", Some(without(&text, &repo.id)?))
    };
    let doomed = if arguments.purge {
        purgeable(&user, &followed, &repo.id)
    } else {
        Vec::new()
    };
    if !arguments.dry_run {
        if let Some(changed) = changed {
            write_text_atomic(&file, &changed)?;
        }
        for path in &doomed {
            let _ = fs::remove_file(path);
        }
        if arguments.purge {
            let _ = fs::remove_dir_all(
                user.wallpaper_repo_sets(&repo.id)
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_default(),
            );
        }
    }
    let report = RemoveReport {
        id: repo.id.clone(),
        action: action.to_owned(),
        purged: doomed.iter().filter_map(|path| hash_of(path)).collect(),
        dry_run: arguments.dry_run,
    };
    let text = format!(
        "{} {action}{}",
        report.id,
        if report.purged.is_empty() {
            String::new()
        } else {
            format!(", {} original(s) purged", report.purged.len())
        }
    );
    let data = serde_json::to_value(report).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

fn purgeable(
    user: &UserPaths,
    followed: &[rachi_wallpaper::repos::Repo],
    id: &str,
) -> Vec<PathBuf> {
    let others: Vec<PathBuf> = followed
        .iter()
        .filter(|repo| repo.id != id)
        .map(|repo| user.wallpaper_repo_sets(&repo.id))
        .collect();
    objects_only_this_repo_refers_to(
        &user.wallpaper_repo_sets(id),
        &others,
        &user.wallpaper_objects(),
    )
}

fn hash_of(path: &std::path::Path) -> Option<String> {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
}
