//! `rachi plugin validate --installed` (05.3), the library part: the files on disk against the
//! receipt, and which plugin directories may be loaded at all.
//!
//! A directory is loaded only when its receipt is valid, its files match it and its manifest
//! reads. Everything else is a finding and the directory stays out.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::manifest::Manifest;
use crate::receipt::{self, Receipt, ReceiptState};
use crate::validate::{Finding, FindingId, finding};

/// A plugin that may be loaded.
#[derive(Clone, Debug, PartialEq)]
pub struct InstalledPlugin {
    pub id: String,
    /// From the receipt; the manifest's own `version` is only what the author wrote.
    pub version: String,
    pub directory: PathBuf,
    pub manifest: Manifest,
    pub receipt: Receipt,
}

/// The result of looking at a plugins directory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scan {
    pub loaded: Vec<InstalledPlugin>,
    pub findings: Vec<Finding>,
}

/// The files of `directory` against the receipt: changed bytes, changed mode, missing and extra
/// files, in the order of the receipt and then the extras by path.
pub fn check_installed(directory: &Path, receipt: &Receipt) -> Vec<Finding> {
    let mut findings = Vec::new();
    for entry in &receipt.files {
        match receipt::fingerprint(&directory.join(&entry.path)) {
            Err(cause) if directory.join(&entry.path).symlink_metadata().is_err() => {
                findings.push(finding(
                    FindingId::ReceiptFileMissing,
                    format!("{}: {cause}", entry.path),
                ));
            }
            Err(cause) => findings.push(finding(
                FindingId::ReceiptHashMismatch,
                format!("{}: {cause}", entry.path),
            )),
            Ok((sha256, mode, size)) => {
                if sha256 != entry.sha256 || size != entry.size {
                    findings.push(finding(
                        FindingId::ReceiptHashMismatch,
                        format!(
                            "{}: sha256 {sha256}, the receipt has {}",
                            entry.path, entry.sha256
                        ),
                    ));
                }
                if mode != entry.mode {
                    findings.push(finding(
                        FindingId::ReceiptModeChanged,
                        format!(
                            "{}: mode {mode:o}, the receipt has {:o}",
                            entry.path, entry.mode
                        ),
                    ));
                }
            }
        }
    }
    let listed: BTreeSet<&str> = receipt
        .files
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    match receipt::list_files(directory) {
        Ok(on_disk) => findings.extend(
            on_disk
                .iter()
                .filter(|path| !listed.contains(path.as_str()))
                .map(|path| finding(FindingId::ReceiptFileExtra, path)),
        ),
        Err(cause) => findings.push(finding(
            FindingId::ReceiptFileMissing,
            format!("{}: {cause}", directory.display()),
        )),
    }
    findings
}

/// What one plugin directory turned out to be.
#[derive(Clone, Debug, PartialEq)]
pub enum Inspected {
    /// May be loaded.
    Plugin(Box<InstalledPlugin>),
    /// Stays out; the findings say why. `receipt` is false when no usable receipt vouches for the
    /// directory (none, or one that cannot be trusted): an unknown directory, not a changed one.
    LeftOut {
        id: String,
        receipt: bool,
        findings: Vec<Finding>,
    },
}

/// Looks at one plugin directory (its name is the plugin id) against the receipts in `receipts_dir`.
pub fn inspect(directory: &Path, receipts_dir: &Path) -> Inspected {
    let id = directory
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let left_out = |receipt, id, findings| Inspected::LeftOut {
        id,
        receipt,
        findings,
    };
    let receipt = match receipt::read(receipts_dir, &id) {
        ReceiptState::Missing => {
            let findings = vec![finding(FindingId::DirectoryWithoutReceipt, &id)];
            return left_out(false, id, findings);
        }
        ReceiptState::Unknown(reason) => {
            let findings = vec![finding(
                FindingId::ReceiptUnknown,
                format!("{id}: {reason}"),
            )];
            return left_out(false, id, findings);
        }
        ReceiptState::Valid(receipt) => receipt,
    };
    let mismatches = check_installed(directory, &receipt);
    if !mismatches.is_empty() {
        return left_out(true, id, mismatches);
    }
    let manifest = fs::read_to_string(directory.join("manifest.json"))
        .map_err(|cause| cause.to_string())
        .and_then(|text| Manifest::parse(&text).map_err(|cause| cause.to_string()));
    match manifest {
        Ok(manifest) => Inspected::Plugin(Box::new(InstalledPlugin {
            version: receipt.version.clone(),
            id,
            directory: directory.to_path_buf(),
            manifest,
            receipt,
        })),
        Err(cause) => {
            let findings = vec![finding(
                FindingId::ManifestUnreadable,
                format!("{id}: {cause}"),
            )];
            left_out(true, id, findings)
        }
    }
}

/// Looks at every subdirectory of `plugins_dir` against the receipts in `receipts_dir`.
/// Directories come in name order.
pub fn scan(plugins_dir: &Path, receipts_dir: &Path) -> Scan {
    let mut outcome = Scan::default();
    for directory in directories_of(plugins_dir) {
        match inspect(&directory, receipts_dir) {
            Inspected::Plugin(plugin) => outcome.loaded.push(*plugin),
            Inspected::LeftOut { findings, .. } => outcome.findings.extend(findings),
        }
    }
    outcome
}

/// Staging and rollback directories (`.<id>.staging`, `.<id>.previous`) start with a dot; a plugin id
/// never does.
fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
}

/// The plugin directories of `plugins_dir` in name order, without the hidden ones.
pub fn directories_of(plugins_dir: &Path) -> Vec<PathBuf> {
    let mut directories: Vec<PathBuf> = fs::read_dir(plugins_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !is_hidden(path))
        .collect();
    directories.sort();
    directories
}
