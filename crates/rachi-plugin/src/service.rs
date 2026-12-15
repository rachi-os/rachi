//! The service of a plugin (05.3): its user unit and the one program that unit may run.
//!
//! The unit is the template `rachi-plugin@.service`; the instance name is the plugin id, which is
//! what the privileged side reads back from the control group ([`crate::identity`]). The template
//! names no program. `rachi plugin run-service <id>` calls [`resolve`], which takes the file the
//! manifest names and keeps it inside the plugin's own `service/` directory.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::install::{Content, Reason, classify};
use crate::installed::InstalledPlugin;

const SERVICE_DIR: &str = "service";
const USER_UNIT: &str = "user";
const EXECUTE_BITS: u32 = 0o111;

/// The unit of plugin `id`: `rachi-plugin@<id>.service`.
pub fn unit_of(id: &str) -> String {
    format!("rachi-plugin@{id}.service")
}

/// Why a manifest's service is not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The kind of unit is not `user`; the value as written.
    NotAUserUnit(String),
    /// One instance per plugin id is one program.
    MoreThanOne,
    /// The path is not a file under `service/`.
    Path(Reason),
    /// The file is not in the receipt, so nothing vouched for its bytes.
    NotInReceipt(String),
    /// The file is missing, not regular, or after resolving links not under `service/`.
    Escapes(String),
    /// The file has no execute bit.
    NotExecutable(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAUserUnit(unit) => {
                write!(formatter, "the service unit kind `{unit}` is not `user`")
            }
            Self::MoreThanOne => {
                formatter.write_str("a plugin has one service in v1.0, the manifest lists more")
            }
            Self::Path(reason) => write!(
                formatter,
                "the service path is not a file under service/ ({reason})"
            ),
            Self::NotInReceipt(path) => write!(formatter, "{path} is not in the receipt"),
            Self::Escapes(path) => {
                write!(formatter, "{path} is not a regular file inside service/")
            }
            Self::NotExecutable(path) => write!(formatter, "{path} is not executable"),
        }
    }
}

/// The program of the plugin's service, as an absolute path with links resolved, or `None` when
/// the manifest has no service. A bare name `x` is `service/x`; a path must start with `service/`.
/// The file must be listed in the receipt (whose hashes `installed::scan` already checked), stay
/// under `<plugin>/service/` after links are resolved, be regular and executable.
pub fn resolve(plugin: &InstalledPlugin) -> Result<Option<PathBuf>, Refusal> {
    let services = &plugin.manifest.services;
    let Some(service) = services.first() else {
        return Ok(None);
    };
    if services.len() > 1 {
        return Err(Refusal::MoreThanOne);
    }
    if service.unit != USER_UNIT {
        return Err(Refusal::NotAUserUnit(service.unit.clone()));
    }
    let relative = relative_path(&service.exec);
    match classify(&relative) {
        Ok(Content::Service) => {}
        Ok(_) => return Err(Refusal::Path(Reason::UnknownKind)),
        Err(reason) => return Err(Refusal::Path(reason)),
    }
    if !plugin
        .receipt
        .files
        .iter()
        .any(|entry| entry.path == relative)
    {
        return Err(Refusal::NotInReceipt(relative));
    }
    inside_service_dir(&plugin.directory, &relative)
}

fn relative_path(exec: &str) -> String {
    if Path::new(exec).is_absolute() || exec.starts_with(&format!("{SERVICE_DIR}/")) {
        exec.to_owned()
    } else {
        format!("{SERVICE_DIR}/{exec}")
    }
}

fn inside_service_dir(directory: &Path, relative: &str) -> Result<Option<PathBuf>, Refusal> {
    let escapes = || Refusal::Escapes(relative.to_owned());
    let root = fs::canonicalize(directory.join(SERVICE_DIR)).map_err(|_| escapes())?;
    let file = fs::canonicalize(directory.join(relative)).map_err(|_| escapes())?;
    let metadata = fs::metadata(&file).map_err(|_| escapes())?;
    if !file.starts_with(&root) || !metadata.is_file() {
        return Err(escapes());
    }
    if metadata.permissions().mode() & EXECUTE_BITS == 0 {
        return Err(Refusal::NotExecutable(relative.to_owned()));
    }
    Ok(Some(file))
}
