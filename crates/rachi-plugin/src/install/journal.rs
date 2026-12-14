//! The journal of one install: written first, removed last, kept next to the receipt. What it
//! names is what a rollback removes, so a crash in the middle is recoverable.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::Layout;

/// The paths one install creates, before it creates them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub id: String,
    /// Where the files are laid out, next to the target.
    pub staging: PathBuf,
    /// Where the staging directory is renamed to.
    pub plugin_dir: PathBuf,
}

impl Journal {
    /// Writes the journal whole or not at all.
    pub fn write(&self, layout: &Layout) -> io::Result<()> {
        fs::create_dir_all(&layout.receipts_dir)?;
        let temp = layout
            .receipts_dir
            .join(format!(".{}.journal.tmp", self.id));
        let mut file = File::create(&temp)?;
        file.write_all(&serde_json::to_vec_pretty(self).map_err(io::Error::other)?)?;
        file.sync_all()?;
        fs::rename(&temp, layout.journal_path(&self.id))
    }

    /// The journal of `id`, if an install left one.
    pub fn read(layout: &Layout, id: &str) -> io::Result<Option<Self>> {
        match fs::read(layout.journal_path(id)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(io::Error::other),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(cause) => Err(cause),
        }
    }

    pub fn remove(layout: &Layout, id: &str) -> io::Result<()> {
        ignore_missing(fs::remove_file(layout.journal_path(id)))
    }
}

pub(super) fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
