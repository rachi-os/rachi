//! `rachi wallpaper maint crawl zastavok`: a category page followed to its picture pages, fetched like `fetch`
//! does, the library refreshed at the end.

use std::path::Path;

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, Report};
use rachi_wallpaper_net::FetchOptions;
use serde_json::Value;

use super::download::{Pace, fetcher, finish, minimum};

#[derive(Args)]
pub struct CrawlArgs {
    #[command(subcommand)]
    source: Source,
}

#[derive(Subcommand)]
enum Source {
    /// Crawl a zastavok.net category or listing page
    ///
    /// `robots.txt` is read first and a disallowed address is never requested; requests keep the interval of
    /// `zastavok.net` in `wall.toml`. The test-only `RACHI_ZASTAVOK_BASE` replaces the address of the host.
    Zastavok(ZastavokArgs),
}

#[derive(Args)]
struct ZastavokArgs {
    /// A zastavok.net category or listing address
    url: String,
    /// How many new pictures to follow (pages the index or the rejections know do not count)
    #[arg(long, default_value_t = 10)]
    limit: usize,
    /// Refuse smaller images, `WxH`; listing links that say a smaller size are not followed
    #[arg(long, value_name = "WxH")]
    atleast: Option<String>,
    /// The genre that names the entries and is written into them
    #[arg(long)]
    genre: Option<String>,
    #[command(flatten)]
    pace: Pace,
}

pub fn run(root: &Path, arguments: &CrawlArgs) -> Result<Report<Value>, AgentError> {
    let Source::Zastavok(found) = &arguments.source;
    let options = FetchOptions {
        min_size: minimum(found.atleast.as_ref())?,
        genre: found.genre.clone().filter(|name| !name.is_empty()),
        ..FetchOptions::default()
    };
    let mut fetcher = fetcher(root, &found.pace)?;
    let results = fetcher.crawl_zastavok(&found.url, found.limit, &options)?;
    finish(root, &fetcher, &results)
}
