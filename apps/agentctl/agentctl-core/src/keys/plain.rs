use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;

use super::KeySource;
use crate::crypto::Key;
use crate::fsutil::write_atomic;

const SWITCH: &str = "AGENTCTL_INSECURE_PLAIN_KEY";
const FILE_NAME: &str = "master.key";

/// The master key as a file `<data>/master.key` (0600). For tests and
/// development only: anyone who can read the file can open the store. Made
/// only by [`PlainFileKey::from_env`], so no code path picks it by accident.
#[derive(Debug)]
pub struct PlainFileKey {
    path: PathBuf,
}

impl PlainFileKey {
    /// The plain key in `data_dir` when the environment has
    /// `AGENTCTL_INSECURE_PLAIN_KEY=1`; otherwise `None`.
    pub fn from_env(env: &HashMap<String, String>, data_dir: &Path) -> Option<Self> {
        (env.get(SWITCH).map(String::as_str) == Some("1")).then(|| Self {
            path: data_dir.join(FILE_NAME),
        })
    }

    #[cfg(test)]
    pub(super) fn for_test(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(FILE_NAME),
        }
    }
}

impl KeySource for PlainFileKey {
    fn load(&self) -> Result<Option<Key>, AgentError> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(Some(Key::from_bytes(&bytes)?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(AgentError::internal(error)),
        }
    }

    fn store(&self, key: &Key) -> Result<(), AgentError> {
        write_atomic(&self.path, key.expose()).map_err(AgentError::internal)
    }

    fn remove(&self) -> Result<(), AgentError> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(AgentError::internal(error)),
        }
    }
}
