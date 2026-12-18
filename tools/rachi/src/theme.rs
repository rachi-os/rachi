//! `rachi theme build|show` (spec 05.6).
//!
//! `build` checks `design/tokens` against the schema `Theme` and builds the base theme of both schemes; it
//! writes only under `--out` and never into a user's configuration. `show` is what the shell host runs: it
//! reads the theme in force (the user's `Theme.json`, or the base of the package while no theme was applied),
//! checks the whole of it and prints it by property path. A theme that lacks a key is an error naming the key.
//!
//! `findings` is the check of `rachi doctor`: the theme in force is refused (05.6 rule 1).

use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_doctor::{Finding, Fix, Severity};
use rachi_paths::{SystemPaths, UserPaths};
use rachi_theme::ThemeError;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::Environment;
use crate::plugin::user_paths;

/// The scheme of the base shown while no theme was applied. The default of `theme.scheme` is an open
/// question of the spec (05.6, 3); this is the fallback until it is decided.
const FALLBACK_SCHEME: &str = "dark";
const UI_FILE: &str = "ui";

/// The theme in force does not pass the schema: the shell keeps the one it had, or its own fallback.
pub const REFUSED: &str = "theme.refused";

/// The ids `rachi doctor` can raise about the theme.
pub fn finding_ids() -> Vec<&'static str> {
    vec![REFUSED]
}

#[derive(Args)]
pub struct BuildArguments {
    /// The token directory
    #[arg(long, value_name = "DIR", default_value = "design/tokens")]
    tokens: PathBuf,
    /// Write `Theme-<scheme>.json` into this directory; without it the tokens are only checked
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Args)]
pub struct ShowArguments {
    /// Read this file instead of the theme in force
    #[arg(long, value_name = "FILE")]
    file: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Check the design tokens and build the base theme of both schemes
    Build(BuildArguments),
    /// Print the checked theme in force, by property path: what the shell fills its `Theme` from
    Show(ShowArguments),
}

/// One scheme of the base.
#[derive(Serialize, JsonSchema)]
struct BuiltTheme {
    scheme: String,
    /// Where it is written; absent without `--out`.
    file: Option<String>,
    /// The file did not hold this content before.
    changed: bool,
}

/// What `rachi theme build` prints.
#[derive(Serialize, JsonSchema)]
struct Built {
    contract: u64,
    tokens: String,
    /// The number of keys of the schema, each present once in every theme.
    keys: usize,
    aliases: usize,
    dry_run: bool,
    themes: Vec<BuiltTheme>,
}

/// What `rachi theme show` prints.
#[derive(Serialize, JsonSchema)]
struct Shown {
    /// The file the theme was read from.
    file: String,
    /// `user` for the applied theme, `base` for the one the package ships, `file` for `--file`.
    layer: String,
    /// Every property of the `Theme` interface by its path, checked as a whole.
    theme: Map<String, Value>,
    /// The paths whose change means the theme must be read again: the file it was read from and the user's
    /// settings of the look. For a file that does not exist yet (the user's theme before one is applied, the
    /// settings before one is made), the first path on the way to it that does not exist.
    watch: Vec<String>,
    /// The user's theme does not exist yet; `watch` names what will appear on the way to it.
    pending: bool,
}

/// A theme or tokens that do not hold: invalid input naming the key.
fn refused(error: &ThemeError, file: &Path) -> AgentError {
    let refusal = AgentError::invalid_input(format!("{}: {error}", file.display()));
    match error.key() {
        Some(key) => refusal.detail("argument", key),
        None => refusal,
    }
}

fn printed<Data: Serialize>(data: &Data) -> Result<Value, AgentError> {
    serde_json::to_value(data).map_err(AgentError::internal)
}

fn file_name(scheme: &str) -> String {
    format!("Theme-{scheme}.json")
}

fn write(file: &Path, text: &str) -> Result<(), AgentError> {
    let failed =
        |cause: std::io::Error| AgentError::internal(format!("{}: {cause}", file.display()));
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    let mut temporary = file.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    fs::write(&temporary, text)
        .and_then(|()| fs::rename(&temporary, file))
        .map_err(failed)
}

/// `build` is the base of a package, never a user's theme: only `rachi theme apply` writes there (05.6).
fn refuse_the_profile(out: &Path, environment: &Environment) -> Result<(), AgentError> {
    let Some(user) = user_paths(environment) else {
        return Ok(());
    };
    let absolute = std::path::absolute(out).map_err(AgentError::internal)?;
    if absolute.starts_with(user.config_dir()) {
        return Err(AgentError::invalid_input(
            "theme build never writes into the user's configuration; choose another --out",
        )
        .detail("argument", "--out")
        .detail("value", out.display().to_string()));
    }
    Ok(())
}

fn build(
    arguments: &BuildArguments,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    if let Some(out) = &arguments.out {
        refuse_the_profile(out, environment)?;
    }
    let base = rachi_theme::build(&arguments.tokens)
        .map_err(|error| refused(&error, &arguments.tokens))?;
    let dry_run = arguments.dry_run.dry_run;
    let mut themes = Vec::new();
    for (scheme, theme) in &base.themes {
        let mut text = serde_json::to_string_pretty(theme).map_err(AgentError::internal)?;
        text.push('\n');
        let file = arguments
            .out
            .as_ref()
            .map(|out| out.join(file_name(scheme)));
        let changed = file
            .as_ref()
            .is_some_and(|file| fs::read_to_string(file).ok().as_deref() != Some(text.as_str()));
        if let Some(file) = file.as_ref().filter(|_| changed && !dry_run) {
            write(file, &text)?;
        }
        themes.push(BuiltTheme {
            scheme: scheme.clone(),
            file: file.map(|file| file.display().to_string()),
            changed,
        });
    }
    let built = Built {
        contract: base.contract,
        tokens: arguments.tokens.display().to_string(),
        keys: rachi_theme::keys().len(),
        aliases: base.aliases,
        dry_run,
        themes,
    };
    let lines: Vec<String> = built
        .themes
        .iter()
        .map(|theme| match (&theme.file, theme.changed, dry_run) {
            (None, _, _) => format!("{}: {} keys, checked", theme.scheme, built.keys),
            (Some(file), false, _) => format!("{}: {file} is up to date", theme.scheme),
            (Some(file), true, true) => format!("{}: would write {file}", theme.scheme),
            (Some(file), true, false) => format!("{}: wrote {file}", theme.scheme),
        })
        .collect();
    Ok(Report::ok(printed(&built)?, lines.join("\n")))
}

/// The theme the shell shows and its layer: the applied one, or the base of the package.
fn in_force(system: &SystemPaths, user: Option<&UserPaths>) -> (PathBuf, &'static str) {
    match user.map(UserPaths::shell_theme_file) {
        Some(applied) if applied.exists() => (applied, "user"),
        _ => (system.theme_dir().join(file_name(FALLBACK_SCHEME)), "base"),
    }
}

/// What `rachi doctor` says about the theme. Nothing while no package ships a base theme: a system without
/// the shell shows none.
pub fn findings(system: &SystemPaths, user: Option<&UserPaths>) -> Vec<Finding> {
    if !system.theme_dir().is_dir() {
        return Vec::new();
    }
    let (file, _) = in_force(system, user);
    let refusal = match fs::read_to_string(&file) {
        Ok(text) => match rachi_theme::flatten(&text) {
            Ok(_) => return Vec::new(),
            Err(error) => match error.key() {
                Some(key) => format!("key `{key}`: {error}"),
                None => error.to_string(),
            },
        },
        Err(cause) => format!("cannot be read: {cause}"),
    };
    vec![Finding {
        id: REFUSED,
        severity: Severity::Warning,
        evidence: format!("{}: {refusal}", file.display()),
        fix: Some(Fix {
            hint: "The shell keeps the theme it had; correct the key, or apply a theme again"
                .to_owned(),
            command: Some("rachi theme show".to_owned()),
            auto: false,
        }),
    }]
}

fn show(arguments: &ShowArguments, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user = user_paths(environment);
    let (file, layer) = match &arguments.file {
        Some(file) => (file.clone(), "file"),
        None => in_force(&environment.system, user.as_ref()),
    };
    let text = fs::read_to_string(&file).map_err(|cause| {
        AgentError::invalid_input(format!("no theme at {}: {cause}", file.display()))
    })?;
    let mut theme = rachi_theme::flatten(&text).map_err(|error| refused(&error, &file))?;
    let (effects, motion) = crate::ui::live_state(environment)?;
    theme.insert("ui.effects".to_owned(), effects);
    theme.insert("ui.motion".to_owned(), motion);
    let settings = user.as_ref().map(|user| user.config_file(UI_FILE));
    let applied = user
        .as_ref()
        .filter(|_| arguments.file.is_none())
        .map(UserPaths::shell_theme_file);
    let watched: Vec<PathBuf> = [Some(file.clone()), applied, settings]
        .into_iter()
        .flatten()
        .collect();
    let watch = crate::watch::list(&watched);
    let shown = Shown {
        file: file.display().to_string(),
        layer: layer.to_owned(),
        pending: arguments.file.is_none() && layer != "user",
        theme,
        watch,
    };
    let text = format!("{} ({layer}), {} properties", shown.file, shown.theme.len());
    Ok(Report::ok(printed(&shown)?, text))
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Build(arguments) => build(arguments, environment),
        Command::Show(arguments) => show(arguments, environment),
    }
}

/// `rachi schema theme`: the schema of `Theme.json` (`file`) and of what each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "file": rachi_theme::json_schema(),
        "commands": {
            "build": output_schema::<Built>(),
            "show": output_schema::<Shown>(),
        },
        "doctor": finding_ids(),
    }))
}
