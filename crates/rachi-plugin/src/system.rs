//! The system plugins' revision and receipts, raised by a pacman hook (05.3, open question 3).
//!
//! The package manager lays system plugins down in `SystemPaths::plugins_dir`; `rachi plugin` does
//! not install them, so nobody wrote their receipts or raised the revision. After a transaction
//! the hook calls [`bump`], which
//!
//! 1. writes a receipt for every plugin directory whose manifest reads and whose receipt is
//!    missing or differs from the files (a package that was installed or updated),
//! 2. removes the receipt of a plugin whose directory is gone (a package that was removed),
//! 3. raises `revision.json` once.
//!
//! Receipts come from the directory itself (version and kinds from its `manifest.json`), so the
//! hook needs no list of what the transaction touched and the order of several plugins in one
//! transaction does not matter. The revision is raised *after* the receipts, so the shell never
//! rereads a set whose receipts are behind; a crash between them is repaired by running the hook
//! again, which raises it.
//!
//! **One raise per transaction.** The caller passes a transaction id; it is kept in a marker file
//! (a volatile directory, gone at restart, so a reused process id cannot be mistaken for an old
//! transaction). A call with the id the marker holds does nothing. Without an id there is no
//! guard and every call raises. The marker is written last, after the raise.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::install::Layout;
use crate::manifest::Manifest;
use crate::receipt::{self, Receipt, ReceiptState};
use crate::revision::{self, BumpError, PlaceState};

const MAX_TRANSACTION_BYTES: usize = 128;
const REVISION_FILE: &str = "revision.json";

/// What a bump did, or with a dry run would do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bumped {
    /// The transaction was already done: nothing was written.
    pub skipped: bool,
    /// Plugins whose receipt was written (new or changed), by id.
    pub refreshed: Vec<String>,
    /// Plugins whose receipt was removed because their directory is gone.
    pub removed: Vec<String>,
    /// Directories whose manifest does not read: left without a receipt.
    pub unreadable: Vec<String>,
    /// The revision in `revision.json` afterwards; none when it does not exist yet (dry run).
    pub revision: Option<u64>,
}

#[derive(Debug)]
pub enum SystemError {
    BadTransaction(String),
    Io(io::Error),
    Revision(BumpError),
}

impl std::fmt::Display for SystemError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadTransaction(id) => write!(
                formatter,
                "`{id}` is not a transaction id: 1 to {MAX_TRANSACTION_BYTES} letters, digits, `.`, `-`, `_`"
            ),
            Self::Io(cause) => write!(formatter, "{cause}"),
            Self::Revision(cause) => write!(formatter, "{cause:?}"),
        }
    }
}

impl std::error::Error for SystemError {}

impl From<io::Error> for SystemError {
    fn from(cause: io::Error) -> Self {
        Self::Io(cause)
    }
}

#[derive(Serialize, Deserialize)]
struct Marker {
    transaction: String,
}

fn check_transaction(transaction: Option<&str>) -> Result<(), SystemError> {
    let Some(id) = transaction else {
        return Ok(());
    };
    let plain = |character: char| character.is_ascii_alphanumeric() || "._-".contains(character);
    if id.is_empty() || id.len() > MAX_TRANSACTION_BYTES || !id.chars().all(plain) {
        return Err(SystemError::BadTransaction(id.to_owned()));
    }
    Ok(())
}

fn done_already(marker: &Path, transaction: Option<&str>) -> bool {
    let Some(id) = transaction else {
        return false;
    };
    fs::read(marker)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Marker>(&bytes).ok())
        .is_some_and(|found| found.transaction == id)
}

fn write_marker(marker: &Path, transaction: &str) -> io::Result<()> {
    if let Some(parent) = marker.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = marker.with_extension("tmp");
    let mut file = File::create(&temp)?;
    let body = Marker {
        transaction: transaction.to_owned(),
    };
    file.write_all(&serde_json::to_vec(&body).map_err(io::Error::other)?)?;
    file.sync_all()?;
    fs::rename(&temp, marker)
}

/// The receipts to write, each with its id, the ids to remove and the unreadable directories.
struct Work {
    write: Vec<Receipt>,
    remove: Vec<String>,
    unreadable: Vec<String>,
}

fn subdirectories(directory: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .filter(|(name, _)| !name.starts_with('.'))
        .collect();
    found.sort();
    found
}

fn expected_receipt(id: &str, directory: &Path) -> Option<Receipt> {
    let manifest =
        Manifest::parse(&fs::read_to_string(directory.join("manifest.json")).ok()?).ok()?;
    if manifest.id != id {
        return None;
    }
    Receipt::of_directory(id, &manifest.version, directory, manifest.kinds).ok()
}

/// Ids that have a receipt file of their own in `receipts_dir`.
fn receipt_ids(receipts_dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(receipts_dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".json")?.to_owned();
            (!name.starts_with('.') && name != REVISION_FILE).then_some(stem)
        })
        .filter(|id| matches!(receipt::read(receipts_dir, id), ReceiptState::Valid(_)))
        .collect();
    ids.sort();
    ids
}

fn work(layout: &Layout) -> Work {
    let packages = subdirectories(&layout.plugins_dir);
    let mut found = Work {
        write: Vec::new(),
        remove: Vec::new(),
        unreadable: Vec::new(),
    };
    for (id, directory) in &packages {
        match expected_receipt(id, directory) {
            None => found.unreadable.push(id.clone()),
            Some(wanted) => match receipt::read(&layout.receipts_dir, id) {
                ReceiptState::Valid(current) if current == wanted => {}
                _ => found.write.push(wanted),
            },
        }
    }
    found.remove = receipt_ids(&layout.receipts_dir)
        .into_iter()
        .filter(|id| !packages.iter().any(|(name, _)| name == id))
        .collect();
    found
}

fn current_revision(layout: &Layout) -> Option<u64> {
    match revision::read(&layout.revision_file) {
        PlaceState::Known(found) => Some(found.revision),
        _ => None,
    }
}

fn report(work: &Work, layout: &Layout) -> Bumped {
    Bumped {
        skipped: false,
        refreshed: work.write.iter().map(|found| found.id.clone()).collect(),
        removed: work.remove.clone(),
        unreadable: work.unreadable.clone(),
        revision: current_revision(layout),
    }
}

/// What [`bump`] would do, writing nothing.
pub fn plan(
    layout: &Layout,
    marker: &Path,
    transaction: Option<&str>,
) -> Result<Bumped, SystemError> {
    check_transaction(transaction)?;
    if done_already(marker, transaction) {
        return Ok(Bumped {
            skipped: true,
            revision: current_revision(layout),
            ..Bumped::default()
        });
    }
    Ok(report(&work(layout), layout))
}

/// Refreshes the receipts of the system plugins and raises the system revision, once per
/// `transaction` (see the module docs).
pub fn bump(
    layout: &Layout,
    marker: &Path,
    transaction: Option<&str>,
) -> Result<Bumped, SystemError> {
    let planned = plan(layout, marker, transaction)?;
    if planned.skipped {
        return Ok(planned);
    }
    let found = work(layout);
    for wanted in &found.write {
        receipt::write(&layout.receipts_dir, wanted)?;
    }
    for id in &found.remove {
        fs::remove_file(receipt::path_of(&layout.receipts_dir, id))?;
    }
    let raised = revision::bump(&layout.revision_file).map_err(SystemError::Revision)?;
    if let Some(id) = transaction {
        write_marker(marker, id)?;
    }
    Ok(Bumped {
        revision: Some(raised.revision),
        ..report(&found, layout)
    })
}
