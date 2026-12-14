//! `rachi wallpaper repo copy`: a fork of a followed repository with the objects of chosen sets mirrored into it.

use clap::Args;
use rachi_agent::{AgentError, Report};
use rachi_wallpaper::repos::{Kind, Repo};
use rachi_wallpaper_net::mirror::{MirrorPlan, apply_mirror, plan_mirror};
use rachi_wallpaper_net::token::{TokenResolver, guard_write};
use rachi_wallpaper_net::{GhCli, GhRunner, SystemClock, clock_seeded_source, upload_throttle};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::gh_plan::{Operation, execute, text};
use super::network;
use super::repo_add::slug_of;
use super::repo_follow::{self, Follow};
use super::repo_user::{find_repo, merged, user_paths};
use crate::Environment;

/// Shown in a dry run, which has no token and so does not know your account.
const ACCOUNT_PLACEHOLDER: &str = "<your-account>";

#[derive(Args)]
pub struct Copy {
    /// The `id` of the followed repository to copy, as `repo list` shows it
    id: String,
    /// `owner/name` of the fork; by default your account and the source's name
    #[arg(long = "as", value_name = "OWNER/NAME")]
    target: Option<String>,
    /// The sets to mirror (`set-YYYY.MM`); by default the newest
    #[arg(long = "sets", value_name = "SET", num_args = 1..)]
    sets: Vec<String>,
    /// The copy is private; only a private source can be copied so (a fork keeps its source's visibility)
    #[arg(long)]
    private: bool,
    /// Say what would be done and how many bytes would move, change nothing (no token needed)
    #[arg(long)]
    dry_run: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CopyReport {
    /// The source `owner/name`
    pub source: String,
    /// The fork `owner/name`
    pub repository: String,
    /// The id the fork is followed under
    pub id: String,
    pub private: bool,
    /// The sets mirrored
    pub sets: Vec<String>,
    /// The calls, in order
    pub operations: Vec<String>,
    /// Bytes downloaded from the source
    pub download_bytes: u64,
    /// Bytes uploaded into the fork (the same files)
    pub upload_bytes: u64,
    /// Objects of the sets that the source's releases do not hold
    pub missing: usize,
    /// `true` once the fork is made, mirrored and in `repos.toml`; `false` with `--dry-run`
    pub added: bool,
    pub dry_run: bool,
}

/// A fork has the visibility of its source: copying a private repository into a public fork would publish it,
/// and a public one cannot be made private.
fn check_visibility(source: &Repo, private: bool) -> Result<(), AgentError> {
    match (source.kind, private) {
        (Kind::Private, false) => Err(AgentError::invalid_input(format!(
            "{} is private: its objects are never copied into a public fork; pass --private",
            source.id
        ))),
        (Kind::Public, true) => Err(AgentError::invalid_input(format!(
            "{} is public: a fork of it is public and cannot be made private by --private",
            source.id
        ))),
        _ => Ok(()),
    }
}

fn fork_operation(source: &str, name: &str, organisation: Option<&str>) -> Operation {
    let mut arguments = text(&["repo", "fork", source, "--clone=false", "--fork-name", name]);
    if let Some(owner) = organisation {
        arguments.extend(text(&["--org", owner]));
    }
    Operation {
        description: format!("gh {}", arguments.join(" ")),
        arguments,
    }
}

fn account_of(runner: &dyn GhRunner) -> Result<String, AgentError> {
    let output = runner.run(&text(&["api", "user", "--jq", ".login"]))?;
    let login = output.stdout.trim();
    if !output.success() || login.is_empty() {
        return Err(AgentError::internal(format!(
            "gh api user failed (code {}): {}",
            output.code,
            output.stderr.trim()
        )));
    }
    Ok(login.to_owned())
}

/// Where the fork goes: its `owner/name`, and the owner when it is not the account itself.
struct Target {
    slug: String,
    name: String,
    organisation: Option<String>,
}

fn target_of(
    requested: Option<&str>,
    source: &Repo,
    account: Option<&str>,
) -> Result<Target, AgentError> {
    let requested = requested.map(slug_of).transpose()?;
    let name = match &requested {
        Some(slug) => slug.rsplit('/').next().unwrap_or_default().to_owned(),
        None => source.url.rsplit('/').next().unwrap_or_default().to_owned(),
    };
    let owner = match (&requested, account) {
        (Some(slug), _) => slug.split('/').next().unwrap_or_default().to_owned(),
        (None, Some(account)) => account.to_owned(),
        (None, None) => ACCOUNT_PLACEHOLDER.to_owned(),
    };
    let organisation =
        (account.is_some_and(|login| !login.eq_ignore_ascii_case(&owner))).then(|| owner.clone());
    Ok(Target {
        slug: format!("{owner}/{name}"),
        name,
        organisation,
    })
}

pub fn run(arguments: &Copy, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user = user_paths(environment)?;
    let followed = merged(environment, &user)?;
    let source = find_repo(&followed, &arguments.id)?;
    check_visibility(source, arguments.private)?;
    let resolver = TokenResolver::from_environment();
    let token = guard_write(&resolver, &source.url, arguments.dry_run)?;
    let runner = token.clone().map(GhCli::from_env);
    let account = runner
        .as_ref()
        .map(|runner| account_of(runner))
        .transpose()?;
    let target = target_of(arguments.target.as_deref(), source, account.as_deref())?;
    let id = target.slug.replace('/', "-").to_lowercase();
    let follow = prepare_follow(arguments, environment, &user, &id, &target, source.kind)?;
    let read_token = match &token {
        Some(token) => Some(token.expose().to_owned()),
        None => network::read_token(source, &resolver)?,
    };
    let known_fork = account.is_some() || arguments.target.is_some();
    let (reader, fork_reader) = network::open_sync(
        &source.url,
        known_fork.then_some(target.slug.as_str()),
        read_token.as_deref(),
    );
    let plan = plan_mirror(&reader, fork_reader.as_ref(), &arguments.sets)?;
    let fork = fork_operation(&source.url, &target.name, target.organisation.as_deref());
    let mut report = report_of(arguments, source, &target, &id, &plan, &fork);
    if let (Some(runner), Some(follow)) = (runner, follow) {
        execute(&runner, std::slice::from_ref(&fork))?;
        let mut throttle = upload_throttle(
            &rachi_wallpaper::Throttle::default(),
            std::rc::Rc::new(SystemClock::new()),
            clock_seeded_source(),
        );
        let work = tempfile::tempdir().map_err(AgentError::internal)?;
        apply_mirror(
            &plan,
            &target.slug,
            &reader,
            &runner,
            &mut throttle,
            work.path(),
        )?;
        follow.write()?;
        report.added = true;
    }
    let summary = if report.added {
        "forked, mirrored and followed"
    } else {
        "plan only, nothing done"
    };
    let lines: Vec<String> = std::iter::once(format!(
        "{} -> {} ({}): {summary}; {} bytes",
        report.source, report.repository, report.id, report.download_bytes
    ))
    .chain(report.operations.iter().map(|line| format!("  {line}")))
    .collect();
    let data = serde_json::to_value(&report).map_err(AgentError::internal)?;
    Ok(Report::ok(data, lines.join("\n")))
}

/// The `repos.toml` change, checked before anything is written; a dry run that does not know the account
/// has no slug to check.
fn prepare_follow(
    arguments: &Copy,
    environment: &Environment,
    user: &rachi_paths::UserPaths,
    id: &str,
    target: &Target,
    kind: Kind,
) -> Result<Option<Follow>, AgentError> {
    if arguments.dry_run && target.slug.contains(ACCOUNT_PLACEHOLDER) {
        return Ok(None);
    }
    repo_follow::prepare(environment, user, id, &target.slug, kind).map(Some)
}

fn report_of(
    arguments: &Copy,
    source: &Repo,
    target: &Target,
    id: &str,
    plan: &MirrorPlan,
    fork: &Operation,
) -> CopyReport {
    let operations = std::iter::once(fork.description.clone())
        .chain(
            plan.steps
                .iter()
                .map(|step| step.describe(&source.url, &target.slug)),
        )
        .collect();
    CopyReport {
        source: source.url.clone(),
        repository: target.slug.clone(),
        id: id.to_owned(),
        private: arguments.private,
        sets: plan.sets.clone(),
        operations,
        download_bytes: plan.bytes(),
        upload_bytes: plan.bytes(),
        missing: plan.missing,
        added: false,
        dry_run: arguments.dry_run,
    }
}
