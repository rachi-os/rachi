//! The journal of rights a plugin service was denied (05.4, ADR-0041): what the doctor reads.
//!
//! One small file in the state directory of the user (`UserPaths::plugin_denials_file`), not memory:
//! the doctor is another process than the daemon that denies, and a denial matters after the login
//! it happened in. The file keeps the last [`LIMIT`] denials and is replaced whole through a temp
//! file and `rename`, so a reader never sees half of it and a plugin that asks all day cannot grow it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How many denials the file keeps; the oldest go first.
pub const LIMIT: usize = 64;

const SCHEMA_VERSION: u32 = 1;

/// The id of the doctor finding for a plugin that asked for what it did not declare.
pub const PERMISSION_DENIED: &str = "plugin.permission_denied";

/// One refusal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Denial {
    pub plugin: String,
    /// `ipc:wm.window_action`, as in `details.right` of the error.
    pub right: String,
    /// Seconds since the Unix epoch.
    pub at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    schema_version: u32,
    denials: Vec<Denial>,
}

/// The denials of a user, newest last. A file that is absent or cannot be read is an empty journal.
pub fn read(file: &Path) -> Vec<Denial> {
    let parsed = fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<File>(&text).ok());
    parsed.map(|journal| journal.denials).unwrap_or_default()
}

/// Writes denials to one file, bounded by [`LIMIT`].
pub struct DenialJournal {
    file: PathBuf,
    limit: usize,
    writing: Mutex<()>,
}

impl DenialJournal {
    pub fn new(file: PathBuf) -> Self {
        Self::bounded(file, LIMIT)
    }

    pub fn bounded(file: PathBuf, limit: usize) -> Self {
        Self {
            file,
            limit,
            writing: Mutex::new(()),
        }
    }

    /// Adds one denial. Never fails the caller: a journal that cannot be written must not turn a
    /// refusal into something else.
    pub fn record(&self, plugin: &str, right: &str) {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let mut denials = read(&self.file);
        denials.push(Denial {
            plugin: plugin.to_owned(),
            right: right.to_owned(),
            at,
        });
        let surplus = denials.len().saturating_sub(self.limit);
        denials.drain(..surplus);
        let _ = self.write(denials);
    }

    fn write(&self, denials: Vec<Denial>) -> io::Result<()> {
        let text = serde_json::to_string(&File {
            schema_version: SCHEMA_VERSION,
            denials,
        })
        .map_err(io::Error::other)?;
        if let Some(directory) = self.file.parent() {
            fs::create_dir_all(directory)?;
        }
        let scratch = self.file.with_extension("json.tmp");
        fs::write(&scratch, text)?;
        fs::rename(&scratch, &self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denial_is_journaled_and_bounded() {
        let directory = tempfile::tempdir().expect("tempdir");
        let file = directory.path().join("state").join("plugin-denials.json");
        let journal = DenialJournal::bounded(file.clone(), 3);
        for number in 0..5 {
            journal.record("clock", &format!("ipc:wm.window_action.{number}"));
        }
        let kept = read(&file);
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[0].right, "ipc:wm.window_action.2");
        assert_eq!(kept[2].right, "ipc:wm.window_action.4");
        assert!(kept.iter().all(|denial| denial.plugin == "clock"));
    }

    #[test]
    fn a_missing_or_broken_file_is_an_empty_journal() {
        let directory = tempfile::tempdir().expect("tempdir");
        let file = directory.path().join("plugin-denials.json");
        assert!(read(&file).is_empty());
        fs::write(&file, "{").expect("write");
        assert!(read(&file).is_empty());
    }
}
