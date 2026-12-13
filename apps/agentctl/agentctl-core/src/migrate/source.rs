//! The ccswitch data directory, read only. Its layout is that of ccswitch's
//! `paths.py`; nothing here writes.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use serde_json::Value;

use super::errors::NO_SOURCE;
use crate::crypto::{self, Key};
use crate::store::AccountId;

const APP: &str = "ccswitch";

/// A ccswitch data directory.
#[derive(Clone, Debug)]
pub struct CcswitchDir {
    data_dir: PathBuf,
}

/// One account of ccswitch, opened.
pub(super) struct SourceAccount {
    pub id: AccountId,
    pub login: Value,
    pub meta: Value,
}

impl CcswitchDir {
    pub fn new(data_dir: impl Into<PathBuf>) -> CcswitchDir {
        CcswitchDir {
            data_dir: data_dir.into(),
        }
    }

    /// `CCSWITCH_HOME/data`, else `XDG_DATA_HOME/ccswitch`, else
    /// `<home>/.local/share/ccswitch`: a pure function of the environment.
    pub fn from_env(env: &HashMap<String, String>, home: &Path) -> CcswitchDir {
        let value = |name: &str| env.get(name).filter(|text| !text.is_empty());
        if let Some(base) = value("CCSWITCH_HOME") {
            return CcswitchDir::new(Path::new(base).join("data"));
        }
        let data_home = value("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        CcswitchDir::new(data_home.join(APP))
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn master_cred(&self) -> PathBuf {
        self.data_dir.join("master.cred")
    }

    fn read(&self, relative: &str) -> Result<Vec<u8>, AgentError> {
        fs::read(self.data_dir.join(relative)).map_err(|cause| {
            let message = if cause.kind() == io::ErrorKind::NotFound {
                format!("no {relative} in {}", self.data_dir.display())
            } else {
                format!("read {relative}: {cause}")
            };
            AgentError::new(NO_SOURCE, message)
        })
    }

    fn read_json(&self, relative: &str) -> Result<Value, AgentError> {
        match fs::read(self.data_dir.join(relative)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(AgentError::internal),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(Value::Null),
            Err(cause) => Err(AgentError::internal(format!("read {relative}: {cause}"))),
        }
    }

    /// Checks `key` against ccswitch's `check.enc`.
    pub(super) fn verify(&self, key: &Key) -> Result<(), AgentError> {
        let check = self.read("check.enc")?;
        crypto::verify_key(key, &check).map_err(|_| {
            AgentError::new(
                super::errors::KEY_REJECTED,
                "the opened key does not open check.enc of ccswitch",
            )
        })
    }

    /// Every account, sorted by name, opened with the ccswitch AAD
    /// `account:<name>`. All are read before anything is written.
    pub(super) fn accounts(&self, key: &Key) -> Result<Vec<SourceAccount>, AgentError> {
        let meta = self.read_json("meta.json")?;
        let mut names = Vec::new();
        let entries = fs::read_dir(self.data_dir.join("accounts"))
            .map_err(|cause| AgentError::new(NO_SOURCE, format!("list accounts: {cause}")))?;
        for entry in entries {
            let path = entry.map_err(AgentError::internal)?.path();
            if path.extension().is_some_and(|extension| extension == "enc")
                && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
            {
                names.push(stem.to_owned());
            }
        }
        names.sort();
        names
            .into_iter()
            .map(|name| {
                let blob = self.read(&format!("accounts/{name}.enc"))?;
                let plaintext = crypto::unseal(key, &blob, &format!("account:{name}"))?;
                Ok(SourceAccount {
                    id: AccountId::new("claude-code", &name)?,
                    login: serde_json::from_slice(&plaintext).map_err(AgentError::internal)?,
                    meta: meta["accounts"][&name].clone(),
                })
            })
            .collect()
    }

    pub(super) fn state(&self) -> Result<Value, AgentError> {
        self.read_json("state.json")
    }
}
