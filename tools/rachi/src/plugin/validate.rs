//! `rachi plugin validate [<dir>] [--installed]`: findings are a report, code 4, not an error.
//!
//! A directory is checked twice: the manifest by `rachi_plugin::validate`, the QML and JavaScript files by
//! `rachi_plugin::qml` (the checker of `rachi-dev qml-lint`). Static, for our own plugins; not a sandbox.

use std::path::Path;

use rachi_agent::{AgentError, Report};
use rachi_plugin::installed::scan;
use rachi_plugin::manifest::Manifest;
use rachi_plugin::qml::{read_text, validate_qml};
use rachi_plugin::validate::{Finding, validate};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::inventory::places;
use super::user_paths;
use crate::Environment;

/// What `rachi plugin validate` prints.
#[derive(Serialize, JsonSchema)]
pub struct Validated {
    /// The directory checked, or `installed`.
    pub target: String,
    pub ok: bool,
    pub findings: Vec<Finding>,
}

/// A manifest is a page of JSON; more than this is not read.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// The manifest of the directory. A `manifest.json` that is a symlink, not a regular file or too large is
/// refused, not read.
fn manifest_of(directory: &Path) -> Result<Manifest, AgentError> {
    let file = directory.join("manifest.json");
    let text = read_text(&file, MAX_MANIFEST_BYTES).map_err(|cause| {
        AgentError::invalid_input(format!("{}: {cause}", file.display()))
            .detail("argument", "path")
            .detail("value", directory.display().to_string())
            .detail("expected", "a directory with a manifest.json")
    })?;
    Manifest::parse(&text)
}

pub fn run(
    path: Option<&Path>,
    installed: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let (target, findings) = match path {
        Some(directory) if !installed => {
            let mut findings = validate(&manifest_of(directory)?);
            findings.extend(validate_qml(directory));
            (directory.display().to_string(), findings)
        }
        _ => {
            let user = user_paths(environment);
            let findings = places(user.as_ref(), &environment.system)
                .iter()
                .flat_map(|place| scan(&place.plugins_dir, &place.receipts_dir).findings)
                .collect();
            ("installed".to_owned(), findings)
        }
    };
    let text = if findings.is_empty() {
        format!("{target}: no findings")
    } else {
        findings
            .iter()
            .map(|finding| format!("{}  {}", finding.id.name(), finding.evidence))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let ok = findings.is_empty();
    let data = serde_json::to_value(Validated {
        target,
        ok,
        findings,
    })
    .map_err(AgentError::internal)?;
    Ok(if ok {
        Report::ok(data, text)
    } else {
        Report::problems(data, text)
    })
}
