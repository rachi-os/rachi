//! `rachi wallpaper maint publish`: the files of the entries of `sources.toml` into the `objects-<hex>` releases.

use std::path::Path;
use std::rc::Rc;

use clap::Args;
use rachi_agent::{AgentError, Report, ids};
use rachi_wallpaper::publish::format_report;
use rachi_wallpaper::{SourcesFile, WallConfig, decide, get_store, publish_plan};
use rachi_wallpaper_net::{
    GhCli, SystemClock, apply_publish, clock_seeded_source, upload_throttle,
};
use serde_json::Value;

use super::network;

#[derive(Args)]
pub struct PublishArgs {
    /// The store of `wall.toml` or `local/stores.toml` (the public one by default)
    #[arg(long)]
    store: Option<String>,
    /// Read the releases and show what would be created and uploaded, write nothing
    #[arg(long)]
    dry_run: bool,
}

pub fn run(root: &Path, arguments: &PublishArgs) -> Result<Report<Value>, AgentError> {
    let store = get_store(root, arguments.store.as_deref())?;
    let token = if arguments.dry_run {
        None
    } else {
        Some(network::env_token().ok_or_else(|| no_token(&store.repo))?)
    };
    let sources = SourcesFile::read(&root.join(&store.sources))?;
    let plan = publish_plan(root, sources.images())?;
    let readers = network::open(root, &store)?;
    let decision = decide(&plan, &readers.releases)?;
    if let Some(token) = token {
        let config = WallConfig::load(root)?;
        let mut throttle = upload_throttle(
            &config.throttle,
            Rc::new(SystemClock::new()),
            clock_seeded_source(),
        );
        apply_publish(
            &decision,
            &store.repo,
            &GhCli::from_env(token),
            &mut throttle,
        )?;
    }
    let report = decision.report(arguments.dry_run, plan.not_local);
    let data = serde_json::to_value(&report).map_err(AgentError::internal)?;
    Ok(Report::ok(data, format_report(&report)))
}

/// The whole guard of this command until the maintainer guard (T33): a token from the environment or nothing.
fn no_token(repo: &str) -> AgentError {
    AgentError::new(
        ids::AUTH_REQUIRED,
        format!("no write token for {repo}: set GH_TOKEN, or use --dry-run"),
    )
    .detail("action", format!("publish to {repo}"))
}
