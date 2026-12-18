//! `rachi wm generate`: the files of the session's compositor, made from
//! `wm.toml` and `layouts.toml` by its adapter (ADR-0068), with no compositor running.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use rachi_agent::{AgentError, Report, ids};
use rachi_config::{Issue, Layer};
use rachi_wm::{WmToml, adapter};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::compositors::resolve;
use super::{default_wm, printed};
use crate::Environment;
use crate::i18n::write;
use crate::plugin::user_paths;

const WM_FILE: &str = "wm.toml";
const LAYOUTS_FILE: &str = "layouts.toml";

/// One generated file.
#[derive(Serialize, JsonSchema)]
pub struct Generated {
    /// The file's name inside the compositor's configuration directory.
    name: String,
    /// Whether its text differs from what was there.
    changed: bool,
}

/// What `rachi wm generate` prints.
#[derive(Serialize, JsonSchema)]
pub struct Generation {
    /// The compositor the files are for.
    wm: String,
    /// The compositor's directory under the user's configuration home.
    directory_name: String,
    files: Vec<Generated>,
    dry_run: bool,
}

impl Generation {
    fn text(&self) -> String {
        self.files
            .iter()
            .map(|file| {
                let verdict = match (file.changed, self.dry_run) {
                    (false, _) => "unchanged",
                    (true, true) => "would be written",
                    (true, false) => "written",
                };
                format!("{}/{}: {verdict}", self.directory_name, file.name)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn unreadable(file: &str, message: String) -> AgentError {
    rachi_config::invalid(&[Issue {
        layer: Layer::User,
        file: file.to_owned(),
        key: None,
        message,
    }])
}

/// The text of a file of the user, empty when there is none.
fn text_of(path: &Path, name: &str) -> Result<String, AgentError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(cause) if cause.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(cause) => Err(unreadable(name, format!("cannot be read: {cause}"))),
    }
}

/// A refusal of the user's text is a finding of the configuration; any other error stays as it is.
fn as_finding(error: AgentError) -> AgentError {
    if error.id() != ids::INPUT_INVALID.id {
        return error;
    }
    let file = if error.message().starts_with(WM_FILE) {
        WM_FILE
    } else {
        LAYOUTS_FILE
    };
    unreadable(file, error.message().to_owned())
}

/// Makes the files of the session's compositor and writes the ones whose text differs.
pub(crate) fn produce(
    defaults: bool,
    dry_run: bool,
    environment: &Environment,
) -> Result<Generation, AgentError> {
    let id = resolve(&default_wm(environment)?)?;
    let adapter = adapter(id).ok_or_else(|| {
        AgentError::invalid_input(format!("wm.{id} has no adapter in this version"))
    })?;
    let user = user_paths(environment).ok_or_else(|| {
        AgentError::internal(
            "neither HOME nor XDG_CONFIG_HOME says where the user's configuration is",
        )
    })?;
    let source = WmToml {
        text: if defaults {
            String::new()
        } else {
            text_of(&user.config_file("wm"), WM_FILE)?
        },
        layouts: text_of(&user.config_file("layouts"), LAYOUTS_FILE)?,
        ..WmToml::default()
    };
    let made =
        (adapter.generate)(&source, &(adapter.caps)(), &format!("wm.{id}")).map_err(as_finding)?;
    let directory = user.app_config_dir(adapter.config_dir);
    let mut files = Vec::new();
    for (name, text) in &made.files {
        let path = directory.join(name);
        let changed = fs::read_to_string(&path).map_or(true, |earlier| earlier != *text);
        if changed && !dry_run {
            write(&path, text)?;
        }
        files.push(Generated {
            name: name.clone(),
            changed,
        });
    }
    Ok(Generation {
        wm: id.to_owned(),
        directory_name: adapter.config_dir.to_owned(),
        files,
        dry_run,
    })
}

pub fn run(
    defaults: bool,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let generation = produce(defaults, dry_run, environment)?;
    let text = generation.text();
    Ok(Report::ok(printed(&generation)?, text))
}
