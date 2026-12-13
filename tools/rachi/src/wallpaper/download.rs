//! `rachi wallpaper maint fetch` and `maint search`: the images behind addresses or search results go to the
//! inbox of the clone, the library is refreshed at the end, and the exit code is the worst result's.

use std::path::Path;

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, ExitCode, Report};
use rachi_wallpaper::library::rebuild;
use rachi_wallpaper::{Magick, Query};
use rachi_wallpaper_net::sources::PEXELS_KEY_VARIABLE;
use rachi_wallpaper_net::{
    FetchOptions, FetchResult, Fetcher, Http, Rebased, Status, Web, check_size, search_candidates,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::network::{self, WebOptions};

#[derive(Args)]
pub struct Pace {
    /// Double every request interval
    #[arg(long)]
    slow: bool,
    /// Images downloaded per run (the default is `max_downloads` of `wall.toml`, 200)
    #[arg(long, value_name = "N")]
    max_downloads: Option<u32>,
}

#[derive(Args)]
pub struct FetchArgs {
    /// Addresses of pictures or of their pages (Wallhaven, Pexels, Zastavok, Pinterest, a direct image)
    #[arg(required = true)]
    urls: Vec<String>,
    /// Fetch again what the index already knows, and keep near-duplicates
    #[arg(long)]
    force: bool,
    /// Refuse smaller images, `WxH`
    #[arg(long, value_name = "WxH")]
    atleast: Option<String>,
    #[command(flatten)]
    pace: Pace,
}

#[derive(Args)]
pub struct SearchArgs {
    #[command(subcommand)]
    source: Source,
}

#[derive(Subcommand)]
enum Source {
    /// Search Wallhaven (safe-for-work only) and fetch the results
    ///
    /// The test-only `RACHI_WALLHAVEN_API` replaces the API address.
    Wallhaven(WallhavenArgs),
    /// Search Pexels and fetch the results; needs `PEXELS_API_KEY`
    ///
    /// The test-only `RACHI_PEXELS_API` replaces the API address.
    Pexels(PexelsArgs),
}

#[derive(Args)]
struct WallhavenArgs {
    query: String,
    /// Refuse smaller images, `WxH`
    #[arg(long, value_name = "WxH")]
    atleast: Option<String>,
    /// Aspect ratios, for example `16x9`
    #[arg(long)]
    ratios: Option<String>,
    #[arg(long, default_value = "toplist", value_parser = ["toplist", "relevance", "random", "date_added", "views", "favorites"])]
    sorting: String,
    /// How many results to look at
    #[arg(long, default_value_t = 10)]
    limit: usize,
    /// Include the anime category
    #[arg(long)]
    anime: bool,
    /// Leave out the general category
    #[arg(long)]
    no_general: bool,
    #[command(flatten)]
    pace: Pace,
}

#[derive(Args)]
struct PexelsArgs {
    query: String,
    /// How many results to look at
    #[arg(long, default_value_t = 10)]
    limit: usize,
    #[command(flatten)]
    pace: Pace,
}

/// The output of `maint fetch`, `maint search` and `maint crawl`.
#[derive(Serialize, JsonSchema)]
pub struct DownloadReport {
    /// One row per address or result: `status` (`new`, `skipped`, `failed`) and what is known of it.
    results: Vec<Value>,
    /// What the throttle, the filter and the library had to say.
    notes: Vec<String>,
}

pub type RealFetcher = Fetcher<Rebased<Http>, Magick>;

pub fn fetcher(root: &Path, pace: &Pace) -> Result<RealFetcher, AgentError> {
    let options = WebOptions {
        slow: pace.slow,
        max_downloads: pace.max_downloads,
    };
    let (web, filter) = network::open_web(root, &options)?;
    let pexels_key = std::env::var(PEXELS_KEY_VARIABLE).ok();
    Ok(Fetcher::new(
        root,
        web,
        Magick::default(),
        filter,
        pexels_key,
    ))
}

pub(super) fn minimum(atleast: Option<&String>) -> Result<Option<(u32, u32)>, AgentError> {
    atleast
        .map(|text| check_size(text, "--atleast"))
        .transpose()
}

pub fn fetch(root: &Path, arguments: &FetchArgs) -> Result<Report<Value>, AgentError> {
    let options = FetchOptions {
        force: arguments.force,
        min_size: minimum(arguments.atleast.as_ref())?,
        genre: None,
    };
    let mut fetcher = fetcher(root, &arguments.pace)?;
    let mut results = Vec::new();
    for url in &arguments.urls {
        results.push(fetcher.fetch_url(url, &options));
        if fetcher.web().cap_reached() {
            break;
        }
    }
    finish(root, &fetcher, &results)
}

pub fn search(root: &Path, arguments: &SearchArgs) -> Result<Report<Value>, AgentError> {
    let (query, options, pace, limit) = match &arguments.source {
        Source::Wallhaven(found) => (
            Query {
                source: "wallhaven".to_owned(),
                q: found.query.clone(),
                genre: String::new(),
                atleast: found.atleast.clone(),
                ratios: found.ratios.clone(),
                sorting: found.sorting.clone(),
                limit: u32::try_from(found.limit).unwrap_or(u32::MAX),
                anime: found.anime,
                general: !found.no_general,
                ai_art: false,
            },
            FetchOptions {
                min_size: minimum(found.atleast.as_ref())?,
                ..FetchOptions::default()
            },
            &found.pace,
            found.limit,
        ),
        Source::Pexels(found) => (
            Query {
                source: "pexels".to_owned(),
                q: found.query.clone(),
                genre: String::new(),
                atleast: None,
                ratios: None,
                sorting: String::new(),
                limit: u32::try_from(found.limit).unwrap_or(u32::MAX),
                anime: false,
                general: true,
                ai_art: false,
            },
            FetchOptions::default(),
            &found.pace,
            found.limit,
        ),
    };
    let mut fetcher = fetcher(root, pace)?;
    let key = std::env::var(PEXELS_KEY_VARIABLE).ok();
    let candidates = search_candidates(fetcher.web_mut(), key.as_deref(), &query, limit)?;
    let mut results = Vec::new();
    for candidate in &candidates {
        results.push(fetcher.fetch_candidate(candidate, &options));
        if fetcher.web().cap_reached() {
            break;
        }
    }
    finish(root, &fetcher, &results)
}

/// The library follows the inbox; the exit code is the worst failure's (see [`worst_code`]).
pub(super) fn finish(
    root: &Path,
    fetcher: &RealFetcher,
    results: &[FetchResult],
) -> Result<Report<Value>, AgentError> {
    let library = rebuild(root)?;
    let mut notes = fetcher.notes().to_vec();
    notes.extend(fetcher.web().notes());
    notes.extend(
        library
            .warnings
            .iter()
            .map(|text| format!("warning: {text}")),
    );
    let report = DownloadReport {
        results: results.iter().map(FetchResult::to_json).collect(),
        notes,
    };
    let text = text_of(results, &report.notes);
    let data = serde_json::to_value(&report).map_err(AgentError::internal)?;
    let mut answer = Report::ok(data, text);
    answer.code = worst_code(results);
    Ok(answer)
}

/// The numerically biggest code among the failed results: `auth.required` 3 over `input.invalid` 2 over
/// `net.unavailable` 1, as `wall` took the maximum; no failure is 0 (new and skipped are both fine).
fn worst_code(results: &[FetchResult]) -> ExitCode {
    results
        .iter()
        .filter(|result| result.status == Status::Failed)
        .map(|result| {
            result
                .failure
                .as_ref()
                .map_or(ExitCode::Failure, |error| error.code())
        })
        .max_by_key(|code| code.as_u8())
        .unwrap_or(ExitCode::Ok)
}

fn text_of(results: &[FetchResult], notes: &[String]) -> String {
    let rows = results.iter().map(|result| {
        let label = result
            .name
            .as_ref()
            .or(result.slug.as_ref())
            .or(result.url.as_ref())
            .map_or("?", String::as_str);
        let detail = result
            .reason
            .clone()
            .or_else(|| {
                result
                    .failure
                    .as_ref()
                    .map(|error| error.message().to_owned())
            })
            .unwrap_or_default();
        format!("{:8} {label}  {detail}", status_word(result.status))
            .trim_end()
            .to_owned()
    });
    rows.chain(notes.iter().map(|note| format!("note     {note}")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn status_word(status: Status) -> &'static str {
    match status {
        Status::New => "new",
        Status::Skipped => "skipped",
        Status::Failed => "failed",
    }
}
