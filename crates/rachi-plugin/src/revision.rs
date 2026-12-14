//! The revision of a plugin place (05.3): `revision.json` next to the receipts, one per place
//! (`UserPaths::plugin_revision_file`, `SystemPaths::plugin_revision_file`).
//!
//! The file holds `schemaVersion`, the counter `revision` and the time of the write. Every write is
//! a temp file in the same directory and a `rename`, under the exclusive lock of `revision.json.lock`
//! (`File::lock`, `flock(2)` through the standard library): the counter is read and raised under the
//! lock, so parallel installs do not lose an increment, and a reader never sees half a file.
//! A file that cannot be trusted makes the place «unknown» ([`PLACE_UNKNOWN`]).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The `schemaVersion` this code writes and the newest one it reads.
pub const SCHEMA_VERSION: u32 = 1;

/// The id of the doctor finding for a place whose revision cannot be trusted.
pub const PLACE_UNKNOWN: &str = "plugin.place_unknown";

/// How long a series of placement writes is gathered into one revision (proposed; 05.3 open 5).
pub const DEFAULT_WINDOW: Duration = Duration::from_millis(500);

/// The content of `revision.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Revision {
    pub schema_version: u32,
    pub revision: u64,
    /// Seconds since the Unix epoch.
    pub written_at: u64,
}

/// Why a place is unknown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unknown {
    Unreadable(String),
    Corrupt(String),
    /// `schemaVersion` is newer than this code reads; the file is never overwritten.
    Newer(u64),
}

impl Unknown {
    pub fn finding_id(&self) -> &'static str {
        PLACE_UNKNOWN
    }
}

/// What is on disk for one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceState {
    /// No file: the counter has never been raised.
    Absent,
    Known(Revision),
    Unknown(Unknown),
}

/// A raise that could not be done.
#[derive(Debug)]
pub enum BumpError {
    /// The place is unknown and the file is not ours to replace (a newer schema, or unreadable).
    Unknown(Unknown),
    Io(io::Error),
}

impl std::fmt::Display for BumpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(reason) => write!(formatter, "the plugin place is unknown: {reason:?}"),
            Self::Io(cause) => write!(formatter, "revision write failed: {cause}"),
        }
    }
}

impl std::error::Error for BumpError {}

impl From<io::Error> for BumpError {
    fn from(cause: io::Error) -> Self {
        Self::Io(cause)
    }
}

/// The revision of the place whose file is `file`.
pub fn read(file: &Path) -> PlaceState {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return PlaceState::Absent,
        Err(cause) => return PlaceState::Unknown(Unknown::Unreadable(cause.to_string())),
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(cause) => return PlaceState::Unknown(Unknown::Corrupt(cause.to_string())),
    };
    match value.get("schemaVersion").and_then(Value::as_u64) {
        Some(found) if found > u64::from(SCHEMA_VERSION) => {
            PlaceState::Unknown(Unknown::Newer(found))
        }
        Some(_) => match serde_json::from_value(value) {
            Ok(revision) => PlaceState::Known(revision),
            Err(cause) => PlaceState::Unknown(Unknown::Corrupt(cause.to_string())),
        },
        None => PlaceState::Unknown(Unknown::Corrupt("missing field `schemaVersion`".to_owned())),
    }
}

/// Raises the counter by one under the lock and returns what was written. A corrupt file is replaced
/// (the new counter starts at 1: the shell rereads the set on any mismatch); a newer or unreadable
/// one is left alone.
pub fn bump(file: &Path) -> Result<Revision, BumpError> {
    let directory = file.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(directory)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(suffixed(file, ".lock"))?;
    lock.lock()?;
    let next = match read(file) {
        PlaceState::Absent | PlaceState::Unknown(Unknown::Corrupt(_)) => 1,
        PlaceState::Known(found) => found.revision + 1,
        PlaceState::Unknown(other) => return Err(BumpError::Unknown(other)),
    };
    let written_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let revision = Revision {
        schema_version: SCHEMA_VERSION,
        revision: next,
        written_at,
    };
    write_atomically(file, &revision)?;
    Ok(revision)
}

fn write_atomically(file: &Path, revision: &Revision) -> io::Result<()> {
    let staging = suffixed(file, ".tmp");
    let mut text = serde_json::to_string_pretty(revision).map_err(io::Error::other)?;
    text.push('\n');
    let mut temp = File::create(&staging)?;
    temp.write_all(text.as_bytes())?;
    temp.sync_all()?;
    fs::rename(&staging, file)
}

fn suffixed(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Gathers a series of placement writes (a drag of a widget gives dozens) into one revision: the
/// revision is raised once, when no write came for `window`.
#[derive(Clone, Debug)]
pub struct PlaceBatch {
    window: Duration,
    last_write: Option<Instant>,
}

impl Default for PlaceBatch {
    fn default() -> Self {
        Self::new(DEFAULT_WINDOW)
    }
}

impl PlaceBatch {
    pub fn new(window: Duration) -> Self {
        Self {
            window,
            last_write: None,
        }
    }

    pub fn window(&self) -> Duration {
        self.window
    }

    /// A placement was written at `at`.
    pub fn record(&mut self, at: Instant) {
        self.last_write = Some(at);
    }

    /// Raises the revision when a series is pending and `window` has passed since its last write.
    pub fn flush_due(&mut self, file: &Path, now: Instant) -> Result<Option<Revision>, BumpError> {
        match self.last_write {
            Some(last) if now.saturating_duration_since(last) >= self.window => {
                let revision = bump(file)?;
                self.last_write = None;
                Ok(Some(revision))
            }
            _ => Ok(None),
        }
    }
}
