//! Frecency: how often and how lately a row was chosen. The file is JSON with `schemaVersion`,
//! written as a temp file and renamed; the clock is passed in.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use std::{fmt, time::Duration};

use serde::{Deserialize, Serialize};

/// At most this many action ids are kept; when a new one does not fit, the lowest score goes.
pub const DEFAULT_FRECENCY_BOUND: usize = 500;

/// A choice counts half after this long.
pub const HALF_LIFE: Duration = Duration::from_secs(7 * 24 * 3600);

const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    count: u32,
    last_used_ms: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    schema_version: u32,
    records: BTreeMap<String, Record>,
}

#[derive(Debug)]
pub enum FrecencyError {
    Io(io::Error),
    Corrupt(String),
    Newer(u32),
}

impl fmt::Display for FrecencyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "frecency file: {error}"),
            Self::Corrupt(reason) => write!(formatter, "frecency file is corrupt: {reason}"),
            Self::Newer(version) => write!(
                formatter,
                "frecency file is schema {version}, newer than this build"
            ),
        }
    }
}

impl std::error::Error for FrecencyError {}

#[derive(Debug)]
pub struct FrecencyStore {
    path: PathBuf,
    bound: usize,
    records: BTreeMap<String, Record>,
}

impl FrecencyStore {
    /// Loads `path` if it exists. `bound` below 1 is taken as 1.
    pub fn open(path: impl Into<PathBuf>, bound: usize) -> Result<Self, FrecencyError> {
        let path = path.into();
        let records = match fs::read(&path) {
            Ok(bytes) => parse(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(FrecencyError::Io(error)),
        };
        Ok(Self {
            path,
            bound: bound.max(1),
            records,
        })
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// count * 0.5^(age / half-life); 0.0 for an id never chosen. A clock that went back counts as age 0.
    pub fn score(&self, action_id: &str, now_ms: u64) -> f64 {
        self.records
            .get(action_id)
            .map_or(0.0, |record| decayed(record, now_ms))
    }

    /// Counts one choice of `action_id` at `now_ms` and writes the file before returning.
    pub fn record_use(&mut self, action_id: &str, now_ms: u64) -> Result<(), FrecencyError> {
        let is_new = !self.records.contains_key(action_id);
        if is_new && self.records.len() >= self.bound {
            self.evict_lowest(now_ms);
        }
        let record = self.records.entry(action_id.to_owned()).or_insert(Record {
            count: 0,
            last_used_ms: now_ms,
        });
        record.count = record.count.saturating_add(1);
        record.last_used_ms = now_ms;
        self.save().map_err(FrecencyError::Io)
    }

    fn evict_lowest(&mut self, now_ms: u64) {
        let lowest = self
            .records
            .iter()
            .min_by(|left, right| decayed(left.1, now_ms).total_cmp(&decayed(right.1, now_ms)))
            .map(|(key, _)| key.clone());
        if let Some(key) = lowest {
            self.records.remove(&key);
        }
    }

    fn save(&self) -> io::Result<()> {
        let parent = self
            .path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        fs::create_dir_all(parent)?;
        let mut temp_name = self.path.file_name().unwrap_or_default().to_os_string();
        temp_name.push(".tmp");
        let temp_path = parent.join(temp_name);
        let snapshot = Snapshot {
            schema_version: SCHEMA_VERSION,
            records: self.records.clone(),
        };
        let mut file = File::create(&temp_path)?;
        file.write_all(&serde_json::to_vec_pretty(&snapshot).map_err(io::Error::other)?)?;
        file.sync_all()?;
        fs::rename(&temp_path, &self.path)
    }
}

fn decayed(record: &Record, now_ms: u64) -> f64 {
    let age_ms = now_ms.saturating_sub(record.last_used_ms) as f64;
    let half_lives = age_ms / HALF_LIFE.as_millis() as f64;
    f64::from(record.count) * 0.5_f64.powf(half_lives)
}

fn parse(bytes: &[u8]) -> Result<BTreeMap<String, Record>, FrecencyError> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|error| FrecencyError::Corrupt(error.to_string()))?;
    let version = value.get("schemaVersion").and_then(|raw| raw.as_u64());
    if let Some(version) = version.filter(|version| *version > u64::from(SCHEMA_VERSION)) {
        return Err(FrecencyError::Newer(
            u32::try_from(version).unwrap_or(u32::MAX),
        ));
    }
    serde_json::from_value::<Snapshot>(value)
        .map(|snapshot| snapshot.records)
        .map_err(|error| FrecencyError::Corrupt(error.to_string()))
}
