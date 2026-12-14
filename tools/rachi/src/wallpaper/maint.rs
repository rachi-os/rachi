//! `rachi wallpaper maint`: the maintainer commands on the local store of a wallpaper clone, no network.

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, Report, output_schema};
use rachi_wallpaper::PublishReport;
use rachi_wallpaper::add::AddReport;
use rachi_wallpaper::bulk::BulkReport;
use rachi_wallpaper::clock::now_text;
use rachi_wallpaper::entries::{LIST_KEYS, list_json, list_text};
use rachi_wallpaper::library::{LibraryReport, rebuild};
use rachi_wallpaper::rejected::{RejectReport, read_names, reject};
use rachi_wallpaper::review::{ReviewReport, build as build_review};
use rachi_wallpaper::sets::{GcReport, RenameReport, SetReport, build_set, gc, rename};
use serde::Serialize;
use serde_json::{Value, json};

use super::add::{self, AddArgs};
use super::crawl::{self, CrawlArgs};
use super::download::{self, DownloadReport, FetchArgs, SearchArgs};
use super::publish::{self, PublishArgs};
use super::pull::{self, PullArgs, PullReport};

const BYTES_PER_MEGABYTE: f64 = 1_048_576.0;
const CLONE_MARKERS: [&str; 2] = ["wall.toml", "sources.toml"];

#[derive(Args)]
pub struct Maint {
    /// The clone to work on; by default the current directory
    #[arg(long, global = true, value_name = "DIR")]
    clone: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// List the inbox entries
    Inbox,
    /// Rebuild `local/library` (hard links by genre and readable name)
    Library,
    /// Delete the objects no entry and no set refers to
    Gc {
        /// Show what would be deleted, change nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Give an inbox entry another readable name
    Rename { name: String, new_name: String },
    /// Write `local/sets/<name>.json` from the sources file; copies nothing
    SetBuild {
        name: String,
        /// The sources file, relative to the clone
        #[arg(long, value_name = "FILE")]
        sources: Option<String>,
    },
    /// Move inbox entries to `local/rejected` so that a pull never brings them back
    Reject {
        /// Readable inbox names (see `inbox`)
        names: Vec<String>,
        /// A file with one name per line (first tab-separated column; blank and `#` lines are ignored)
        #[arg(long, value_name = "FILE")]
        from_file: Option<PathBuf>,
        /// Why; kept in `local/rejected.json`
        #[arg(long, default_value = "")]
        reason: String,
        /// Show what would be rejected, change nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Write `local/review.html`, a grid of previews of the inbox
    Review,
    /// Write an inbox entry (or, with `--all-inbox`, every new one) to the sources file of a store
    Add(Box<AddArgs>),
    /// Download the pictures behind addresses into the inbox (reads the network)
    ///
    /// Exit code: the biggest code among the failed addresses (3 `auth.required`, 2 `input.invalid`,
    /// 1 `net.unavailable`); 0 when every address is new or skipped.
    Fetch(Box<FetchArgs>),
    /// Search Wallhaven or Pexels and download the results into the inbox (reads the network)
    ///
    /// Same exit code as `fetch`; a search that cannot run (no `PEXELS_API_KEY`, an unreachable API) is an
    /// error of its own.
    Search(SearchArgs),
    /// Follow a category page to its picture pages and download them into the inbox (reads the network)
    ///
    /// Same exit code as `fetch`.
    Crawl(CrawlArgs),
    /// Run the searches of `queries.toml` into the inbox, resumable (reads the network)
    ///
    /// Progress is `local/state.json`; a finished query is not run again without `--again`. Exit code 1 when
    /// something failed and nothing new came, otherwise 0.
    Pull(Box<PullArgs>),
    /// Upload the files of the `sources.toml` entries to the `objects-<hex>` releases (writes to GitHub)
    ///
    /// Needs a write token (`GH_TOKEN`, `GITHUB_TOKEN`, the keyring or `gh auth token`) unless `--dry-run`; an asset already in a release is never
    /// overwritten, one with another digest stops the run (`wallpaper.hash_mismatch`).
    Publish(PublishArgs),
}

/// The clone is a wallpaper clone when it has `wall.toml` or `sources.toml`.
fn clone_root(arguments: &Maint) -> Result<PathBuf, AgentError> {
    let root = match &arguments.clone {
        Some(path) => path.clone(),
        None => std::env::current_dir().map_err(AgentError::internal)?,
    };
    if CLONE_MARKERS
        .iter()
        .any(|marker| root.join(marker).is_file())
    {
        return Ok(root);
    }
    Err(AgentError::invalid_input(format!(
        "{} is not a wallpapers clone (no wall.toml and no sources.toml); use --clone <dir>",
        root.display()
    )))
}

fn answer(data: &impl Serialize, text: String) -> Result<Report<Value>, AgentError> {
    let data = serde_json::to_value(data).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

pub fn run(arguments: &Maint) -> Result<Report<Value>, AgentError> {
    let root = clone_root(arguments)?;
    match &arguments.command {
        Command::Inbox => Ok(Report::ok(list_json(&root), list_text(&root))),
        Command::Library => library(&root),
        Command::Gc { dry_run } => garbage(&root, *dry_run),
        Command::Rename { name, new_name } => {
            let report = rename(&root, name, new_name)?;
            let text = format!("renamed {} to {}", report.old, report.new);
            answer(&report, text)
        }
        Command::SetBuild { name, sources } => set_build(&root, name, sources.as_deref()),
        Command::Reject {
            names,
            from_file,
            reason,
            dry_run,
        } => rejection(&root, names, from_file.as_deref(), reason, *dry_run),
        Command::Add(arguments) => add::run(&root, arguments),
        Command::Fetch(arguments) => download::fetch(&root, arguments),
        Command::Search(arguments) => download::search(&root, arguments),
        Command::Crawl(arguments) => crawl::run(&root, arguments),
        Command::Pull(arguments) => pull::run(&root, arguments),
        Command::Publish(arguments) => publish::run(&root, arguments),
        Command::Review => {
            let report = build_review(&root)?;
            let text = format!("wrote {} ({} images)", report.path, report.images);
            answer(&report, text)
        }
    }
}

fn library(root: &Path) -> Result<Report<Value>, AgentError> {
    let report: LibraryReport = rebuild(root)?;
    let mut lines = vec![format!(
        "{} files in {} ({} linked, {} removed)",
        report.files, report.path, report.linked, report.removed
    )];
    lines.extend(
        report
            .warnings
            .iter()
            .map(|warning| format!("warning: {warning}")),
    );
    answer(&report, lines.join("\n"))
}

fn garbage(root: &Path, dry_run: bool) -> Result<Report<Value>, AgentError> {
    let report = gc(root, dry_run)?;
    let verb = if dry_run { "would delete" } else { "deleted" };
    #[allow(clippy::cast_precision_loss)]
    let megabytes = report.bytes as f64 / BYTES_PER_MEGABYTE;
    let heading = format!(
        "{verb} {} unreferenced objects ({megabytes:.1} MB)",
        report.objects.len()
    );
    let text = std::iter::once(heading)
        .chain(report.objects.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n");
    answer(&report, text)
}

fn set_build(root: &Path, name: &str, sources: Option<&str>) -> Result<Report<Value>, AgentError> {
    let report = build_set(root, name, sources)?;
    let text = format!(
        "wrote {}: {} images, {} present locally; nothing copied",
        report.path, report.images, report.present
    );
    answer(&report, text)
}

fn rejection(
    root: &Path,
    names: &[String],
    from_file: Option<&Path>,
    reason: &str,
    dry_run: bool,
) -> Result<Report<Value>, AgentError> {
    let mut all = names.to_vec();
    if let Some(path) = from_file {
        all.extend(read_names(path)?);
    }
    if all.is_empty() {
        return Err(AgentError::invalid_input(
            "reject needs at least one name or --from-file",
        ));
    }
    let report = reject(root, &all, reason, &now_text(), dry_run)?;
    let verb = if dry_run { "would reject" } else { "rejected" };
    let mut lines = if report.rejected.is_empty() {
        vec![format!("{verb} nothing")]
    } else {
        vec![format!(
            "{verb} {}: {}",
            report.rejected.len(),
            report.rejected.join(", ")
        )]
    };
    lines.extend(
        report
            .unknown
            .iter()
            .map(|name| format!("unknown, skipped: {name}")),
    );
    answer(&report, lines.join("\n"))
}

/// The shape of `inbox --json`: the nine columns of `list`, `null` where an entry has none.
fn inbox_schema() -> Value {
    let columns: serde_json::Map<String, Value> = LIST_KEYS
        .iter()
        .map(|key| ((*key).to_owned(), json!({})))
        .collect();
    json!({
        "type": "object",
        "required": ["entries"],
        "properties": {"entries": {"type": "array", "items": {
            "type": "object", "required": LIST_KEYS, "properties": columns}}},
    })
}

/// The documents the maintainer commands print.
pub fn schema() -> Value {
    json!({
        "maint inbox": inbox_schema(),
        "maint library": output_schema::<LibraryReport>(),
        "maint gc": output_schema::<GcReport>(),
        "maint rename": output_schema::<RenameReport>(),
        "maint set-build": output_schema::<SetReport>(),
        "maint reject": output_schema::<RejectReport>(),
        "maint review": output_schema::<ReviewReport>(),
        "maint add": output_schema::<AddReport>(),
        "maint add --all-inbox": output_schema::<BulkReport>(),
        "maint fetch": output_schema::<DownloadReport>(),
        "maint search": output_schema::<DownloadReport>(),
        "maint crawl": output_schema::<DownloadReport>(),
        "maint pull": output_schema::<PullReport>(),
        "maint publish": output_schema::<PublishReport>(),
    })
}
