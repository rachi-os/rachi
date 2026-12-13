//! `rachi wallpaper maint add`: one inbox entry, or `--all-inbox`, into the sources file of a store.

use std::path::Path;

use clap::Args;
use rachi_agent::{AgentError, Report};
use rachi_wallpaper::add::{AddOptions, AddReport, add_entry};
use rachi_wallpaper::bulk::{BulkOptions, BulkReport, add_all, format_report};
use rachi_wallpaper::stores::get_store;
use serde::Serialize;
use serde_json::Value;

#[derive(Args)]
pub struct AddArgs {
    /// Readable name or slug of the inbox entry (see `inbox`)
    slug: Option<String>,
    /// The genre of the entry (one entry only; `--all-inbox` takes each entry's own genre)
    #[arg(long)]
    genre: Option<String>,
    /// Add every inbox entry that is in no store yet
    #[arg(long)]
    all_inbox: bool,
    /// With `--all-inbox`: only N entries
    #[arg(long, value_name = "N")]
    pick: Option<usize>,
    /// With `--pick`: round robin across the genres in `inbox` order
    #[arg(long, value_name = "WHAT", value_parser = ["genres"])]
    spread: Option<String>,
    /// The licence, an SPDX id (the sidecar's by default)
    #[arg(long)]
    licence: Option<String>,
    /// YYYY-MM-DD: the author allowed the work; the answer itself is kept outside the repository
    #[arg(long, value_name = "DATE")]
    permission_date: Option<String>,
    /// YYYY-MM-DD: an unknown licence kept as an owner exception
    #[arg(long, value_name = "DATE")]
    owner_exception: Option<String>,
    /// The id (`<genre>-<NNN>` by default)
    #[arg(long)]
    id: Option<String>,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    author: Option<String>,
    /// Downloaded at install or first start, not only when chosen
    #[arg(long)]
    base: bool,
    /// The store of `wall.toml` or `local/stores.toml` (the public one by default)
    #[arg(long)]
    store: Option<String>,
    /// Show what would be written, change nothing
    #[arg(long)]
    dry_run: bool,
}

fn answer(data: &impl Serialize, text: String) -> Result<Report<Value>, AgentError> {
    let data = serde_json::to_value(data).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

fn invalid(message: &str) -> AgentError {
    AgentError::invalid_input(message)
}

pub fn run(root: &Path, arguments: &AddArgs) -> Result<Report<Value>, AgentError> {
    let store = get_store(root, arguments.store.as_deref())?;
    if arguments.all_inbox {
        return bulk(root, arguments, &store);
    }
    let (Some(slug), Some(genre)) = (&arguments.slug, &arguments.genre) else {
        return Err(invalid("add needs a slug and --genre (or --all-inbox)"));
    };
    if arguments.pick.is_some() || arguments.spread.is_some() {
        return Err(invalid("--pick and --spread go with --all-inbox"));
    }
    let options = AddOptions {
        genre: genre.clone(),
        licence: arguments.licence.clone(),
        permission_date: arguments.permission_date.clone(),
        owner_exception: arguments.owner_exception.clone(),
        author: arguments.author.clone(),
        title: arguments.title.clone(),
        image_id: arguments.id.clone(),
        base: arguments.base,
    };
    let report = add_entry(root, &store, slug, &options, arguments.dry_run)?;
    answer(&report, single_text(&report))
}

fn single_text(report: &AddReport) -> String {
    let verb = if report.dry_run { "would add" } else { "added" };
    format!(
        "{verb} {} to store {}\n{}",
        report.id, report.store, report.entry
    )
}

fn bulk(
    root: &Path,
    arguments: &AddArgs,
    store: &rachi_wallpaper::Store,
) -> Result<Report<Value>, AgentError> {
    if arguments.slug.is_some() || arguments.genre.is_some() {
        return Err(invalid("--all-inbox takes no slug and no --genre"));
    }
    let options = BulkOptions {
        licence: arguments.licence.clone(),
        owner_exception: arguments.owner_exception.clone(),
        pick: arguments.pick,
        spread_genres: arguments.spread.is_some(),
        dry_run: arguments.dry_run,
    };
    let report: BulkReport = add_all(root, store, &options)?;
    answer(&report, format_report(&report))
}
