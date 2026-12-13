//! `rachi wallpaper maint pull`: the searches of `queries.toml` into the inbox, resumable. The library and the
//! review page are refreshed at the end of a real run; `--dry-run` plans and touches nothing.

use std::path::{Path, PathBuf};

use clap::Args;
use rachi_agent::{AgentError, ExitCode, Report};
use rachi_wallpaper::library::rebuild;
use rachi_wallpaper::review::build as build_review;
use rachi_wallpaper::{Query, load_queries};
use rachi_wallpaper_net::{GenreSummary, PullOptions, PullSummary, Web};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::download::{Pace, fetcher};

const QUERIES_FILE: &str = "queries.toml";

#[derive(Args)]
pub struct PullArgs {
    /// Run only the queries of this genre
    #[arg(long)]
    genre: Option<String>,
    /// Run only the queries of this source (`wallhaven`, `pexels`)
    #[arg(long)]
    source: Option<String>,
    /// Lower the limit of every query to this
    #[arg(long, value_name = "N")]
    limit: Option<u32>,
    /// Run again the queries an earlier run finished
    #[arg(long)]
    again: bool,
    /// Plan what would be fetched; request no picture, write nothing
    #[arg(long)]
    dry_run: bool,
    /// The queries file; by default `queries.toml` in the clone
    #[arg(long, value_name = "FILE")]
    queries: Option<PathBuf>,
    #[command(flatten)]
    pace: Pace,
}

/// The output of `maint pull`.
#[derive(Serialize, JsonSchema)]
pub struct PullReport {
    /// Per genre: `new`, `skipped` and `failed`, each a list of rows with an `id` (`<source>/<slug>`, or the
    /// query key for a query that could not run) and a `reason` or an `error` and `code`.
    genres: Value,
    /// Queries skipped as finished, the Pexels key missing, the download cap, what the throttle said.
    notes: Vec<String>,
    /// The review page written at the end; absent with `--dry-run`.
    review: Option<String>,
}

fn chosen(root: &Path, arguments: &PullArgs) -> Result<Vec<Query>, AgentError> {
    let path = arguments
        .queries
        .clone()
        .unwrap_or_else(|| root.join(QUERIES_FILE));
    let queries: Vec<Query> = load_queries(&path)?
        .into_iter()
        .filter(|query| {
            arguments
                .genre
                .as_ref()
                .is_none_or(|genre| &query.genre == genre)
        })
        .filter(|query| {
            arguments
                .source
                .as_ref()
                .is_none_or(|source| &query.source == source)
        })
        .collect();
    if queries.is_empty() {
        return Err(AgentError::invalid_input(
            "no query matches --genre and --source",
        ));
    }
    Ok(queries)
}

fn genres_json(summary: &PullSummary) -> Value {
    let rows = |genre: &GenreSummary| json!({"new": genre.new, "skipped": genre.skipped, "failed": genre.failed});
    let genres: Map<String, Value> = summary
        .genres
        .iter()
        .map(|(name, genre)| (name.clone(), rows(genre)))
        .collect();
    Value::Object(genres)
}

fn text_of(summary: &PullSummary, review: Option<&str>) -> String {
    let mut lines = Vec::new();
    for (name, genre) in &summary.genres {
        lines.push(format!(
            "{name}: new {}, skipped {}, failed {}",
            genre.new.len(),
            genre.skipped.len(),
            genre.failed.len()
        ));
        lines.extend(genre.failed.iter().map(|row| {
            format!(
                "  failed {}: {}",
                row["id"].as_str().unwrap_or("?"),
                row["error"].as_str().unwrap_or("")
            )
        }));
    }
    lines.extend(summary.notes.iter().map(|note| format!("note: {note}")));
    lines.extend(review.map(|path| format!("review: {path}")));
    lines.join("\n")
}

/// 1 (`net.unavailable`, what a failed query or download is) when something failed and nothing is new, as
/// `wall pull` exited; any new picture makes the run a success.
fn exit_code(summary: &PullSummary) -> ExitCode {
    let count = |rows: fn(&GenreSummary) -> usize| -> usize {
        summary.genres.iter().map(|(_, genre)| rows(genre)).sum()
    };
    if count(|genre| genre.failed.len()) > 0 && count(|genre| genre.new.len()) == 0 {
        ExitCode::Failure
    } else {
        ExitCode::Ok
    }
}

pub fn run(root: &Path, arguments: &PullArgs) -> Result<Report<Value>, AgentError> {
    let queries = chosen(root, arguments)?;
    let options = PullOptions {
        dry_run: arguments.dry_run,
        limit_cap: arguments.limit,
        again: arguments.again,
    };
    let mut fetcher = fetcher(root, &arguments.pace)?;
    let mut summary = fetcher.pull(&queries, &options)?;
    summary.notes.extend(fetcher.notes().iter().cloned());
    summary.notes.extend(fetcher.web().notes());
    let mut review = None;
    if !arguments.dry_run {
        let library = rebuild(root)?;
        summary.notes.extend(
            library
                .warnings
                .iter()
                .map(|text| format!("warning: {text}")),
        );
        review = Some(build_review(root)?.path);
    }
    let report = PullReport {
        genres: genres_json(&summary),
        notes: summary.notes.clone(),
        review: review.clone(),
    };
    let data = serde_json::to_value(&report).map_err(AgentError::internal)?;
    let mut answer = Report::ok(data, text_of(&summary, review.as_deref()));
    answer.code = exit_code(&summary);
    Ok(answer)
}
