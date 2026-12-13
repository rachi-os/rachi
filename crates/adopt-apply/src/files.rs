//! Copies of the files the plan replaces, so that undo can put them back.

use std::path::{Path, PathBuf};

use rachi_host::Host;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::record::Record;
use crate::stat::{Ownership, ownership_of};

/// One file of `files_to_replace`. A file that did not exist has no copy and
/// no owner: undo removes what the run laid there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacedFile {
    pub path: String,
    /// `false`: the marker "did not exist".
    pub existed: bool,
    /// Mode and owner at the time of the copy; absent with `existed == false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership: Option<Ownership>,
}

impl Record {
    /// Where the copy of `path` lies: the same path below `files/`.
    pub fn copy_of(&self, path: &str) -> PathBuf {
        self.files_dir().join(path.trim_start_matches('/'))
    }

    /// Copies every file of `paths` that exists, notes the ones that do not,
    /// and writes the index last, so an index that is there describes copies
    /// that are all there.
    pub fn keep_files(&self, host: &mut dyn Host, paths: &[String]) -> Result<Vec<ReplacedFile>> {
        let mut kept = Vec::new();
        for path in paths {
            kept.push(self.keep_file(host, path)?);
        }
        let index = serde_json::to_vec_pretty(&kept)?;
        host.write_atomic(&self.files_index_path(), &index, 0o600)?;
        Ok(kept)
    }

    fn keep_file(&self, host: &mut dyn Host, path: &str) -> Result<ReplacedFile> {
        let Some(content) = host.read(Path::new(path))? else {
            return Ok(ReplacedFile {
                path: path.to_owned(),
                existed: false,
                ownership: None,
            });
        };
        let ownership = ownership_of(host, path)?;
        host.write_atomic(&self.copy_of(path), &content, ownership.mode)?;
        Ok(ReplacedFile {
            path: path.to_owned(),
            existed: true,
            ownership: Some(ownership),
        })
    }

    /// Adds one file to the record after the index was written: the copy is
    /// made now, so the file must not have been changed yet. Used for a file
    /// that only a later step touches.
    pub fn keep_extra(&self, host: &mut dyn Host, path: &str) -> Result<ReplacedFile> {
        let kept = self.keep_file(host, path)?;
        self.add_to_index(host, kept.clone())?;
        Ok(kept)
    }

    /// Notes that a step laid `path`, which was not there before: undo
    /// removes it. A path the index already has is left as it is.
    pub fn note_laid(&self, host: &mut dyn Host, path: &str) -> Result<()> {
        let entry = ReplacedFile {
            path: path.to_owned(),
            existed: false,
            ownership: None,
        };
        self.add_to_index(host, entry)
    }

    fn add_to_index(&self, host: &mut dyn Host, entry: ReplacedFile) -> Result<()> {
        let mut index = self.replaced_files(host)?;
        if index.iter().any(|known| known.path == entry.path) {
            return Ok(());
        }
        index.push(entry);
        host.write_atomic(
            &self.files_index_path(),
            &serde_json::to_vec_pretty(&index)?,
            0o600,
        )?;
        Ok(())
    }

    /// The index of the copies: what was kept and what did not exist.
    pub fn replaced_files(&self, host: &mut dyn Host) -> Result<Vec<ReplacedFile>> {
        let bytes = self.read(host, &self.files_index_path())?;
        Ok(serde_json::from_slice(&bytes)?)
    }
}
