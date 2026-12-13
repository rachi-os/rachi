//! The encrypted account store (10.2): logins sealed one per file, plain
//! metadata and state next to them.
//!
//! ```text
//! <data>/check.enc                      key check
//! <data>/accounts/<provider>/<name>.enc AES-256-GCM, AAD `<provider>/<name>`
//! <data>/meta.json                      per-account facts, not secret
//! <data>/state.json                     active account, history, queues
//! ```

mod documents;
mod error;
mod id;
#[cfg(test)]
mod tests;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use serde_json::Value;

use crate::crypto::{self, Key};
use crate::fsutil::{create_private_dir, write_atomic};

pub use documents::HISTORY_LIMIT;
pub use error::{errors, not_found, not_initialized};
pub use id::{AccountId, ProviderId};

use error::{already_exists, io_failure};

const CHECK_FILE: &str = "check.enc";
const ACCOUNTS_DIR: &str = "accounts";
const BLOB_EXTENSION: &str = "enc";

/// The store in one data directory. Holds no key: every call that reads or
/// writes a login takes it.
#[derive(Clone, Debug)]
pub struct Store {
    data_dir: PathBuf,
}

impl Store {
    pub fn new(data_dir: impl Into<PathBuf>) -> Store {
        Store {
            data_dir: data_dir.into(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn check_file(&self) -> PathBuf {
        self.data_dir.join(CHECK_FILE)
    }

    fn provider_dir(&self, provider: &ProviderId) -> PathBuf {
        self.data_dir.join(ACCOUNTS_DIR).join(provider.as_str())
    }

    fn blob_path(&self, id: &AccountId) -> PathBuf {
        self.data_dir
            .join(ACCOUNTS_DIR)
            .join(id.provider())
            .join(format!("{}.{BLOB_EXTENSION}", id.name()))
    }

    /// Whether `initialize` has run in this directory.
    pub fn initialized(&self) -> bool {
        self.check_file().exists()
    }

    /// Creates the directories and writes the key check.
    pub fn initialize(&self, key: &Key) -> Result<(), AgentError> {
        create_private_dir(&self.data_dir.join(ACCOUNTS_DIR))
            .map_err(|cause| io_failure("create the store", cause))?;
        let check = crypto::make_check(key)?;
        write_atomic(&self.check_file(), &check)
            .map_err(|cause| io_failure("write check.enc", cause))
    }

    /// Fails with `store.not_initialized` before `initialize`, with
    /// `store.bad_key` when the key is not the store's.
    pub fn verify(&self, key: &Key) -> Result<(), AgentError> {
        let check = match fs::read(self.check_file()) {
            Ok(bytes) => bytes,
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Err(not_initialized()),
            Err(cause) => return Err(io_failure("read check.enc", cause)),
        };
        Ok(crypto::verify_key(key, &check)?)
    }

    /// The account names of a provider, sorted.
    pub fn names(&self, provider: &str) -> Result<Vec<String>, AgentError> {
        let directory = self.provider_dir(&ProviderId::new(provider)?);
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(cause) => return Err(io_failure("list accounts", cause)),
        };
        let mut names = Vec::new();
        for entry in entries {
            let path = entry
                .map_err(|cause| io_failure("list accounts", cause))?
                .path();
            if path
                .extension()
                .is_some_and(|extension| extension == BLOB_EXTENSION)
                && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
            {
                names.push(stem.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn exists(&self, id: &AccountId) -> bool {
        self.blob_path(id).exists()
    }

    /// Seals `login` (a JSON object) with a `savedAt` stamp in milliseconds.
    pub fn save_login(&self, key: &Key, id: &AccountId, login: &Value) -> Result<(), AgentError> {
        let mut stamped = login.clone();
        if let Some(object) = stamped.as_object_mut() {
            object.insert("savedAt".to_owned(), Value::from(documents::now_ms()));
        }
        let plaintext = serde_json::to_vec(&stamped).map_err(AgentError::internal)?;
        let blob = crypto::seal(key, &plaintext, &id.aad())?;
        write_atomic(&self.blob_path(id), &blob).map_err(|cause| io_failure("write account", cause))
    }

    pub fn load_login(&self, key: &Key, id: &AccountId) -> Result<Value, AgentError> {
        let blob = match fs::read(self.blob_path(id)) {
            Ok(bytes) => bytes,
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Err(not_found(id)),
            Err(cause) => return Err(io_failure("read account", cause)),
        };
        let plaintext = crypto::unseal(key, &blob, &id.aad())?;
        serde_json::from_slice(&plaintext).map_err(AgentError::internal)
    }

    /// Deletes the blob, the meta entry, and `active` when it was this account.
    pub fn remove(&self, id: &AccountId) -> Result<(), AgentError> {
        match fs::remove_file(self.blob_path(id)) {
            Ok(()) => {}
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Err(not_found(id)),
            Err(cause) => return Err(io_failure("remove account", cause)),
        }
        let mut meta = self.meta()?;
        documents::meta_entries_mut(&mut meta, id.provider()).remove(id.name());
        self.save_meta(&meta)?;
        let mut state = self.state()?;
        if documents::active(&state, id.provider()) == Some(id.name()) {
            documents::set_active(&mut state, id.provider(), None);
        }
        self.save_state(state)
    }

    /// Moves an account to another name within its provider; the blob is
    /// re-sealed under the new AAD. Refuses a name that is taken.
    pub fn rename(
        &self,
        key: &Key,
        id: &AccountId,
        new_name: &str,
    ) -> Result<AccountId, AgentError> {
        let target = id.with_name(new_name)?;
        if self.exists(&target) {
            return Err(already_exists(&target));
        }
        let login = self.load_login(key, id)?;
        self.save_login(key, &target, &login)?;
        fs::remove_file(self.blob_path(id)).map_err(|cause| io_failure("remove account", cause))?;
        let mut meta = self.meta()?;
        let entries = documents::meta_entries_mut(&mut meta, id.provider());
        if let Some(entry) = entries.remove(id.name()) {
            entries.insert(target.name().to_owned(), entry);
        }
        self.save_meta(&meta)?;
        let mut state = self.state()?;
        if documents::active(&state, id.provider()) == Some(id.name()) {
            documents::set_active(&mut state, id.provider(), Some(target.name()));
        }
        self.save_state(state)?;
        Ok(target)
    }
}
