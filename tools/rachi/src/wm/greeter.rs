//! The compositor of the session, as `/etc/rachi/greeter.toml` keeps it
//! (spec 22.1): the key `wm`, the id of the compositor without its kind.
//!
//! The file is edited in place: comments and the keys of the greeter stay. A
//! file that is not valid is an error and is never written over.

use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use rachi_host::{Host, HostError};
use rachi_module::errors::CONFIG_INVALID;
use toml_edit::{DocumentMut, Item};

const KEY: &str = "wm";
const SCHEMA: i64 = 1;
const FILE_MODE: u32 = 0o644;

/// The compositor of a system whose `greeter.toml` does not name one.
pub const FALLBACK: &str = "niri";

pub struct Greeter {
    path: PathBuf,
    document: DocumentMut,
}

fn host_error(error: HostError) -> AgentError {
    if error.is_denied() {
        AgentError::new(rachi_agent::ids::AUTH_REQUIRED, error.to_string())
    } else {
        AgentError::internal(error)
    }
}

impl Greeter {
    /// A missing file is one that names nothing.
    pub fn read(host: &mut dyn Host, path: &Path) -> Result<Self, AgentError> {
        let invalid = |reason: &str| {
            AgentError::new(CONFIG_INVALID, format!("{}: {reason}", path.display()))
                .detail("path", path.display().to_string())
                .detail("reason", reason)
        };
        let Some(bytes) = host.read(path).map_err(host_error)? else {
            return Ok(Self {
                path: path.to_owned(),
                document: DocumentMut::new(),
            });
        };
        let text = String::from_utf8(bytes).map_err(|_| invalid("not UTF-8"))?;
        let document: DocumentMut = text
            .parse()
            .map_err(|cause: toml_edit::TomlError| invalid(cause.message()))?;
        if document.get(KEY).is_some_and(|item| !item.is_str()) {
            return Err(invalid("`wm` is not a string"));
        }
        Ok(Self {
            path: path.to_owned(),
            document,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The compositor the file names.
    pub fn wm(&self) -> Option<&str> {
        self.document.get(KEY).and_then(Item::as_str)
    }

    /// Whether the file changed: `false` when it named the compositor already.
    pub fn set(&mut self, wm: &str) -> bool {
        if self.wm() == Some(wm) {
            return false;
        }
        if !self.document.contains_key("schema") {
            self.document["schema"] = toml_edit::value(SCHEMA);
        }
        self.document[KEY] = toml_edit::value(wm);
        true
    }

    pub fn write(&self, host: &mut dyn Host) -> Result<(), AgentError> {
        host.write_atomic(&self.path, self.document.to_string().as_bytes(), FILE_MODE)
            .map_err(host_error)
    }
}
