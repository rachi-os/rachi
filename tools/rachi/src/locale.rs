//! `rachi locale set|reset --session` (spec 23.1): the language of the session.
//!
//! It is `language = "<tag>"` of the user's `locale.toml`, the file `rachi i18n show` reads first; `set` writes
//! the key and `reset` removes it, so the environment (`LC_ALL`, `LC_MESSAGES`, `LANG`) says the language
//! again. The file is edited in place and replaced as a whole: comments and other keys stay, no reader sees
//! half of it, and a file that does not read is never written over. A running shell watches the file and
//! follows without a restart.
//!
//! The system locale (`--system`) is another setting and is not written by this version: asking for it is a
//! refusal, and nothing of the system is touched.

use std::fs;
use std::path::Path;

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, ids, output_schema};
use rachi_config::ids::CONFIG_INVALID;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};
use toml_edit::DocumentMut;

use crate::Environment;
use crate::i18n::{LANGUAGE_KEY, language_after, texts_from, write};
use crate::plugin::user_paths;

#[derive(Args)]
pub struct Scope {
    /// The language of this user's session: `language` of the user's `locale.toml`
    #[arg(long, conflicts_with = "system")]
    session: bool,
    /// The locale of the system; not changed by this version
    #[arg(long)]
    system: bool,
}

#[derive(Args)]
pub struct SetArguments {
    /// The language tag, such as `ru` or `pt-BR` (`pt_BR.UTF-8` is read as `pt-BR`)
    lang: String,
    #[command(flatten)]
    scope: Scope,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Args)]
pub struct ResetArguments {
    #[command(flatten)]
    scope: Scope,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Subcommand)]
pub enum Command {
    /// Choose the language of the session; the running shell follows
    Set(SetArguments),
    /// Leave the language of the session to the environment again
    Reset(ResetArguments),
}

/// What `rachi locale set` and `rachi locale reset` print.
#[derive(Serialize, JsonSchema)]
struct Changed {
    /// `session`: the only scope this version writes.
    scope: String,
    /// The user's language file.
    file: String,
    /// What the file names after the command; absent after `reset`.
    language: Option<String>,
    /// What the file named before; absent when it named none.
    previous: Option<String>,
    /// The file does not hold this content yet (under `--dry-run`: would be written).
    changed: bool,
    dry_run: bool,
    /// The language in force after the command.
    effective: String,
    /// Who says it: `user` (the file), `environment` or `default`.
    source: String,
    /// The languages a message is looked for in, in order.
    chain: Vec<String>,
    /// The first language of the chain the shipped catalogs have; absent when none has one and every text is
    /// shown as its id.
    texts_from: Option<String>,
}

fn refuse_the_scope(scope: &Scope) -> Result<(), AgentError> {
    if scope.system {
        return Err(AgentError::new(
            ids::MODULE_DEFERRED,
            "the locale of the system is not changed by this version; use --session for the language of the session",
        )
        .detail("module", "locale.system"));
    }
    if !scope.session {
        return Err(AgentError::invalid_input(
            "say which language is meant: --session (the system locale, --system, is not changed by this version)",
        )
        .detail("argument", "--session")
        .detail("expected", "--session"));
    }
    Ok(())
}

fn unreadable(file: &Path, key: &str, message: &str) -> AgentError {
    AgentError::new(
        CONFIG_INVALID,
        format!("{}: {message}; the file is left as it is", file.display()),
    )
    .detail(
        "issues",
        json!([{
            "layer": "user",
            "file": file.display().to_string(),
            "key": key,
            "message": message,
        }]),
    )
}

/// The file as a document and the language it names. A missing file names none.
fn read(file: &Path) -> Result<(Option<DocumentMut>, Option<String>), AgentError> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => return Ok((None, None)),
        Err(cause) => return Err(unreadable(file, "", &format!("cannot be read: {cause}"))),
    };
    let document: DocumentMut = text.parse().map_err(|cause: toml_edit::TomlError| {
        unreadable(file, "", &format!("not TOML: {}", cause.message()))
    })?;
    let language = match document.get(LANGUAGE_KEY) {
        None => None,
        Some(item) => Some(
            item.as_str()
                .and_then(rachi_i18n::normalize)
                .ok_or_else(|| {
                    unreadable(
                        file,
                        LANGUAGE_KEY,
                        "`language` is not a language tag such as \"ru\" or \"pt-BR\"",
                    )
                })?,
        ),
    };
    Ok((Some(document), language))
}

fn change(
    scope: &Scope,
    language: Option<String>,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    refuse_the_scope(scope)?;
    let user = user_paths(environment)
        .ok_or_else(|| AgentError::internal("the home directory of the user is not known"))?;
    let file = user.language_file();
    let (document, previous) = read(&file)?;
    let changed = previous != language;
    if changed && !dry_run {
        let mut document = document.unwrap_or_default();
        match &language {
            Some(language) => match document
                .get_mut(LANGUAGE_KEY)
                .and_then(|item| item.as_value_mut())
            {
                Some(value) => {
                    let decor = value.decor().clone();
                    *value = toml_edit::Value::from(language.as_str());
                    *value.decor_mut() = decor;
                }
                None => document[LANGUAGE_KEY] = toml_edit::value(language.as_str()),
            },
            None => {
                document.remove(LANGUAGE_KEY);
            }
        }
        write(&file, &document.to_string())?;
    }
    let (effective, source) = language_after(language.clone());
    let chain = rachi_i18n::chain(&effective);
    let texts_from = texts_from(environment, &chain);
    let mut lines = vec![match (&language, changed, dry_run) {
        (Some(language), true, false) => format!("the language of the session is {language}"),
        (Some(language), true, true) => {
            format!("would set the language of the session to {language}")
        }
        (Some(language), false, _) => format!("the language of the session is {language} already"),
        (None, true, false) => {
            format!("the environment says the language again: {effective} ({source})")
        }
        (None, true, true) => {
            format!("would leave the language to the environment: {effective} ({source})")
        }
        (None, false, _) => format!("no language is set for the session: {effective} ({source})"),
    }];
    match &texts_from {
        Some(from) if *from != effective => lines.push(format!(
            "no catalog of {effective}: the texts come from {from}"
        )),
        Some(_) => {}
        None => lines.push(format!(
            "no catalog of {}: every text is shown as its id",
            chain.join(", ")
        )),
    }
    let data = Changed {
        scope: "session".to_owned(),
        file: file.display().to_string(),
        language,
        previous,
        changed,
        dry_run,
        effective,
        source: source.to_owned(),
        chain,
        texts_from,
    };
    Ok(Report::ok(
        serde_json::to_value(&data).map_err(AgentError::internal)?,
        lines.join("\n"),
    ))
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Set(arguments) => {
            let language = rachi_i18n::normalize(&arguments.lang).ok_or_else(|| {
                AgentError::invalid_input(format!(
                    "`{}` is not a language tag such as `ru` or `pt-BR`",
                    arguments.lang
                ))
                .detail("argument", "lang")
                .detail("value", arguments.lang.clone())
                .detail("expected", "a language tag: ru, pt-BR, pt_BR.UTF-8")
            })?;
            change(
                &arguments.scope,
                Some(language),
                arguments.dry_run.dry_run,
                environment,
            )
        }
        Command::Reset(arguments) => change(
            &arguments.scope,
            None,
            arguments.dry_run.dry_run,
            environment,
        ),
    }
}

/// `rachi schema locale`: what each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "set": output_schema::<Changed>(),
            "reset": output_schema::<Changed>(),
        },
    }))
}
