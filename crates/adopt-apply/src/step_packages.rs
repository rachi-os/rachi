//! The step `install_packages`: what is missing comes from the package
//! manager, and only that is recorded as added, so undo removes exactly it.

use std::path::{Path, PathBuf};

use rachi_host::Host;
use serde_json::{Value, json};

use crate::error::Result;
use crate::hooks::hook_arguments;
use crate::step_run::StepRun;

const REPOSITORY: &str = "rachi-adopt";
const CONFIG_FILE: &str = "pacman-repository.conf";

/// Choices of one apply that the plan does not carry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyOptions {
    /// A directory that holds a package repository (`repo-add` database and
    /// packages). Passed to the package manager as one more repository
    /// without signature checks. For offline use and tests only: the VM
    /// tests install from the repository image this way. Nothing is added
    /// when it is `None`.
    pub repository: Option<PathBuf>,
}

pub(crate) fn run(
    host: &mut dyn Host,
    run: &StepRun<'_>,
    packages: &[String],
    replaced: &[String],
    options: &ApplyOptions,
) -> Result<Value> {
    let installed: Vec<String> = run
        .record
        .packages_before(host)?
        .installed
        .iter()
        .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
        .collect();
    let added: Vec<&String> = packages
        .iter()
        .filter(|name| !installed.contains(name))
        .collect();
    if added.is_empty() {
        return Ok(json!({ "added_packages": [] }));
    }
    run.progress(host, json!({ "added_packages": added }))?;
    let config = match &options.repository {
        Some(directory) => Some(write_config(host, run, directory)?),
        None => None,
    };
    let hooks = hook_arguments(host, run.record, run.paths)?;
    let mut argv = vec!["pacman", "--sync", "--needed", "--noconfirm"];
    argv.extend(hooks.iter().map(String::as_str));
    if let Some(config) = config.as_deref() {
        argv.extend(["--config", config]);
    }
    for path in replaced {
        argv.extend(["--overwrite", path.as_str()]);
    }
    argv.extend(added.iter().map(|name| name.as_str()));
    host.run(&argv, None)?.checked(&argv)?;
    Ok(json!({ "added_packages": added }))
}

/// The system's own configuration with the one repository put first, kept in
/// the record so the run can be read afterwards. First, because the package
/// manager takes a package from the first repository that has it: after the
/// system's repositories it would go to their mirrors for what the offline
/// repository already holds.
fn write_config(host: &mut dyn Host, run: &StepRun<'_>, directory: &Path) -> Result<String> {
    let system_path = run.paths.package_manager_config();
    let section = format!(
        "[{REPOSITORY}]\nSigLevel = Optional TrustAll\nServer = file://{}\n\n",
        directory.display()
    );
    let system = host
        .read(&system_path)?
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let text = with_section_first(&system, &section);
    let path = run.record.dir().join(CONFIG_FILE);
    host.write_atomic(&path, text.as_bytes(), 0o600)?;
    Ok(path.to_string_lossy().into_owned())
}

/// `section` placed before the first repository of `system` (any section but
/// `[options]`), or after everything when it has none.
fn with_section_first(system: &str, section: &str) -> String {
    let mut text = String::new();
    let mut placed = false;
    for line in system.lines() {
        let trimmed = line.trim();
        if !placed && trimmed.starts_with('[') && trimmed != "[options]" {
            text.push_str(section);
            placed = true;
        }
        text.push_str(line);
        text.push('\n');
    }
    if !placed {
        if text.is_empty() {
            text.push_str("[options]\nArchitecture = auto\n");
        }
        text.push('\n');
        text.push_str(section);
    }
    text
}
