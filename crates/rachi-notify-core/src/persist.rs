//! The history file: JSON, written as a temp file next to it and renamed.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::{Entry, NotificationId};

/// The `schemaVersion` this code writes and the newest one it reads.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u32,
    pub next_id: NotificationId,
    pub dnd: bool,
    pub entries: Vec<Entry>,
}

pub enum LoadError {
    Io(io::Error),
    Corrupt(String),
    Newer(u32),
}

/// `Ok(None)` when there is no file yet.
pub fn load(path: &Path) -> Result<Option<Snapshot>, LoadError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(LoadError::Io(error)),
    };
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|error| LoadError::Corrupt(error.to_string()))?;
    let version = value.get("schemaVersion").and_then(|raw| raw.as_u64());
    if let Some(version) = version.filter(|version| *version > u64::from(SCHEMA_VERSION)) {
        return Err(LoadError::Newer(u32::try_from(version).unwrap_or(u32::MAX)));
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(|error| LoadError::Corrupt(error.to_string()))
}

pub fn save(path: &Path, snapshot: &Snapshot) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temp_name = path.file_name().unwrap_or_default().to_os_string();
    temp_name.push(".tmp");
    let temp_path = parent.join(temp_name);
    let mut file = File::create(&temp_path)?;
    file.write_all(&serde_json::to_vec_pretty(snapshot).map_err(io::Error::other)?)?;
    file.sync_all()?;
    fs::rename(&temp_path, path)
}
