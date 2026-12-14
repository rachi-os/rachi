//! `rachi wallpaper repo verify`: the checks of `wall verify` against a local clone.

use std::path::PathBuf;

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, ExitCode, Report};
use rachi_wallpaper::{Checks, VerifyReport, get_store, net_unavailable, run_verify};
use serde_json::Value;

use super::{
    network, repo_add, repo_copy, repo_list, repo_new, repo_remove, repo_sync, repo_verify_remote,
};
use crate::Environment;

#[derive(Subcommand)]
pub enum Command {
    /// Check the licences, release digests or a sample of sources of a clone
    ///
    /// `--releases` and `--sample` read the network: the store's GitHub releases and the sources of the
    /// entries, throttled by the clone's `wall.toml`. `GITHUB_TOKEN` is used when set; the test-only
    /// `RACHI_GITHUB_API` replaces the GitHub address.
    Verify(Verify),
    /// List the followed repositories: kind, whether enabled, sets and share downloaded, token status
    ///
    /// Reads `repos.toml` of the user (merged over the one the `rachi-wallpapers` package ships) and what is
    /// in the local store; no network. `auth` is `ok` or `missing` for a private repository (a token is
    /// found or not; it is never shown) and `n/a` for a public one.
    List,
    /// Follow another repository of the same layout
    ///
    /// Reads its latest set's `catalog.json` over the GitHub API and checks the layout (`input.invalid`
    /// otherwise). `--private` needs a token (`auth.required` before anything is read or written). A
    /// repository already followed is not changed. Writes the user's `repos.toml`, keeping its comments.
    Add(repo_add::Add),
    /// Create a new repository of this layout on GitHub and follow it (writes to GitHub)
    ///
    /// Needs `--blank` (`input.invalid` otherwise; a copy of a followed repository is `repo copy`). Creates the
    /// repository (public unless `--private`) and pushes an empty `sources.toml`, a `wall.toml` that lists only
    /// it, a README and the CI workflow; no release. Then adds it to the user's `repos.toml`. Needs a write token
    /// (`auth.required` before anything is done) unless `--dry-run`, which prints the `gh` calls and changes
    /// nothing.
    New(repo_new::New),
    /// Fork a followed repository, mirror its sets into the fork and follow the fork (writes to GitHub)
    ///
    /// `gh repo fork` makes the fork (the text part comes with it); `--as owner/name` names it, by default your
    /// account and the same name. For the sets chosen with `--sets` (default the newest) the `objects-<hex>`
    /// releases are created in the fork and the objects of the sets are downloaded and uploaded into them; a
    /// file the fork already holds is skipped, never overwritten. Each set gets its `set-YYYY.MM` release with
    /// `catalog.json`. Then the fork is added to the user's `repos.toml` as `<owner>-<name>`. A fork keeps the
    /// visibility of its source: a private source needs `--private`, a public one refuses it (`input.invalid`
    /// before anything is read or written), so private objects never reach a public fork. Needs a write token
    /// (`auth.required` before anything is done) unless `--dry-run`, which lists the operations and the bytes to
    /// move and changes nothing.
    Copy(repo_copy::Copy),
    /// Stop following a repository
    ///
    /// A repository the package ships is disabled (`enabled = false`), any other is removed from the user's
    /// `repos.toml`. Downloaded originals stay; `--purge` deletes the ones no other followed repository's
    /// sets refer to, and this repository's set files.
    Remove(repo_remove::Remove),
    /// Download the sets, screen previews and (with `--originals`) originals of the followed repositories
    ///
    /// For each enabled repository (or the one named): the newest set (or `--sets`) is written to
    /// `~/.local/share/rachi/wallpapers/repos/<id>/sets/<set>.json`, the previews to
    /// `~/.cache/rachi/wallpapers/<sha256>.screen.webp` and the originals to the shared
    /// `~/.local/share/rachi/wallpapers/objects/<sha256>.<ext>`; the mirror is asked before the source. A file
    /// already on this machine is never fetched again. A file with the wrong sha256 is thrown away and the run
    /// ends with `wallpaper.hash_mismatch` (1) after the others are done. `--dry-run` lists and writes nothing.
    /// A private repository is read with the token (environment, keyring, `gh auth token`), never printed.
    Sync(repo_sync::Sync),
}

#[derive(Args)]
pub struct Verify {
    /// The store of a clone to check (by default the public one); without `--clone`, the id of a registered
    /// repository, checked over the GitHub API
    store: Option<String>,
    /// Check the licence of every entry against the store's policy
    #[arg(long)]
    licences: bool,
    /// Compare each sha256 with the digest of its release asset
    #[arg(long)]
    releases: bool,
    /// Download this many random sources and compare their hashes
    #[arg(long, value_name = "N")]
    sample: Option<usize>,
    /// The seed of the random choice of `--sample`
    #[arg(long, value_name = "S")]
    seed: Option<u64>,
    /// The clone to check; by default the current directory
    #[arg(long, value_name = "DIR")]
    clone: Option<PathBuf>,
}

impl Verify {
    /// The flags that only a clone can answer: the remote mode refuses them.
    fn local_only_flags(&self) -> Vec<&'static str> {
        [
            (self.licences, "--licences"),
            (self.sample.is_some(), "--sample"),
            (self.seed.is_some(), "--seed"),
        ]
        .into_iter()
        .filter_map(|(given, name)| given.then_some(name))
        .collect()
    }
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Verify(arguments) => verify(arguments, environment),
        Command::List => repo_list::run(environment),
        Command::Add(arguments) => repo_add::run(arguments, environment),
        Command::New(arguments) => repo_new::run(arguments, environment),
        Command::Copy(arguments) => repo_copy::run(arguments, environment),
        Command::Remove(arguments) => repo_remove::run(arguments, environment),
        Command::Sync(arguments) => repo_sync::run(arguments, environment),
    }
}

fn verify(arguments: &Verify, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match (&arguments.clone, &arguments.store) {
        (None, Some(id)) => repo_verify_remote::run(id, arguments.local_only_flags(), environment),
        _ => verify_clone(arguments),
    }
}

fn verify_clone(arguments: &Verify) -> Result<Report<Value>, AgentError> {
    let root = match &arguments.clone {
        Some(path) => path.clone(),
        None => std::env::current_dir().map_err(AgentError::internal)?,
    };
    let store = get_store(&root, arguments.store.as_deref())?;
    let checks = Checks {
        licences: arguments.licences,
        releases: arguments.releases,
        sample: arguments.sample,
        seed: arguments.seed,
    };
    let readers = network::open(&root, &store)?;
    let report = run_verify(&root, &store, checks, &readers.releases, &readers.hasher)?;
    finish(&report, &store.repo)
}

/// The envelope of a finished verification: problems are findings (4), an unreadable sample is `net.unavailable`.
pub fn finish(report: &VerifyReport, repo: &str) -> Result<Report<Value>, AgentError> {
    let data = serde_json::to_value(report).map_err(AgentError::internal)?;
    match report.exit_code() {
        ExitCode::Ok => Ok(Report::ok(data, report.to_text())),
        ExitCode::ProblemsFound => Ok(Report::problems(data, report.to_text())),
        _ => Err(net_unavailable(
            repo,
            "the sample could not read its sources",
        )),
    }
}
