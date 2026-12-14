//! `rachi plugin new <id>`: the scaffold of 05.3, written into an empty or absent directory.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rachi_agent::{AgentError, Report};
use rachi_plugin::errors::TARGET_NOT_EMPTY;
use rachi_plugin::scaffold::{self, File};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

const EXECUTABLE: u32 = 0o755;

/// What `rachi plugin new` prints.
#[derive(Serialize, JsonSchema)]
pub struct Scaffolded {
    /// Nothing was written: this is what would be.
    pub dry_run: bool,
    pub plugin: String,
    /// The directory the plugin is (with `--dry-run`, would be) written to.
    pub directory: String,
    /// The files, relative to the directory, in the order of the scaffold.
    pub files: Vec<String>,
}

pub fn run(plugin: &str, dir: Option<&Path>, dry_run: bool) -> Result<Report<Value>, AgentError> {
    let files = scaffold::files(plugin).map_err(|reason| {
        AgentError::invalid_input(format!("`{plugin}` is not a plugin id: {reason}"))
            .detail("argument", "plugin")
            .detail("value", plugin)
            .detail("expected", "lower-case letters, digits, `.`, `-`, `_`")
    })?;
    let target = dir.unwrap_or_else(|| Path::new(plugin));
    if fs::read_dir(target).is_ok_and(|mut entries| entries.next().is_some()) || target.is_file() {
        return Err(AgentError::new(
            TARGET_NOT_EMPTY,
            format!("{} is not empty", target.display()),
        )
        .detail("path", target.display().to_string()));
    }
    if !dry_run {
        write(&files, target)
            .map_err(|cause| AgentError::internal(format!("{}: {cause}", target.display())))?;
    }
    let names: Vec<String> = files.iter().map(|file| file.path.to_owned()).collect();
    let text = format!(
        "{} {} in {}",
        if dry_run { "would write" } else { "wrote" },
        names.join(", "),
        target.display()
    );
    let data = serde_json::to_value(Scaffolded {
        dry_run,
        plugin: plugin.to_owned(),
        directory: target.display().to_string(),
        files: names,
    })
    .map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}

fn write(files: &[File], target: &Path) -> io::Result<()> {
    let existed = target.is_dir();
    let result = write_all(files, target);
    if result.is_err() && !existed {
        let _ = fs::remove_dir_all(target);
    }
    result
}

fn write_all(files: &[File], target: &Path) -> io::Result<()> {
    for file in files {
        let path = target.join(file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, &file.content)?;
        if file.executable {
            fs::set_permissions(&path, fs::Permissions::from_mode(EXECUTABLE))?;
        }
    }
    Ok(())
}
