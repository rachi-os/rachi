//! The receipt of an installed plugin (05.3): what the install wrote, so that `validate --installed`
//! can tell a changed file from an untouched one.
//!
//! One file per plugin, `<id>.json` in the receipts directory of `rachi-paths`
//! (`UserPaths::plugin_receipts_dir`, `SystemPaths::plugin_receipts_dir`). A receipt that cannot be
//! trusted is not an error of the caller: it makes the plugin directory «unknown».

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The `schemaVersion` this code writes and the newest one it reads.
pub const SCHEMA_VERSION: u32 = 1;

const MODE_MASK: u32 = 0o7777;
const CHUNK_BYTES: usize = 64 * 1024;

/// What the install recorded about one plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Receipt {
    pub schema_version: u32,
    pub id: String,
    /// The installed version. The manifest's `version` is not consulted for it.
    pub version: String,
    /// Every file of the plugin directory, sorted by path.
    pub files: Vec<FileEntry>,
    /// The extension points the install put in place (`kinds` of the manifest).
    pub components: Vec<String>,
}

/// One installed file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    /// Relative to the plugin directory, `/` separated.
    pub path: String,
    /// 64 lower-case hex digits.
    pub sha256: String,
    /// The permission bits (`0o644` is written as 420).
    pub mode: u32,
    pub size: u64,
}

/// What is on disk for one id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReceiptState {
    /// No receipt file.
    Missing,
    /// The file is there but cannot be trusted; the text says why.
    Unknown(String),
    Valid(Receipt),
}

impl Receipt {
    /// A receipt of the files that lie in `directory` now.
    pub fn of_directory(
        id: &str,
        version: &str,
        directory: &Path,
        components: Vec<String>,
    ) -> io::Result<Self> {
        let mut files = Vec::new();
        for path in list_files(directory)? {
            let (sha256, mode, size) = fingerprint(&directory.join(&path))?;
            files.push(FileEntry {
                path,
                sha256,
                mode,
                size,
            });
        }
        Ok(Self {
            schema_version: SCHEMA_VERSION,
            id: id.to_owned(),
            version: version.to_owned(),
            files,
            components,
        })
    }

    /// Reads the text of a receipt; the error says why the receipt is unknown.
    pub fn parse(text: &str) -> Result<Self, String> {
        let value: Value =
            serde_json::from_str(text).map_err(|cause| format!("not valid JSON: {cause}"))?;
        let found = value
            .get("schemaVersion")
            .and_then(Value::as_u64)
            .ok_or_else(|| "missing field `schemaVersion`".to_owned())?;
        if found > u64::from(SCHEMA_VERSION) {
            return Err(format!(
                "schemaVersion {found} is newer than the {SCHEMA_VERSION} this version reads"
            ));
        }
        serde_json::from_value(value).map_err(|cause| cause.to_string())
    }
}

/// Where the receipt of `id` lies.
pub fn path_of(receipts_dir: &Path, id: &str) -> PathBuf {
    receipts_dir.join(format!("{id}.json"))
}

/// The temp file `write` fills before the rename.
pub(crate) fn temp_path_of(receipts_dir: &Path, id: &str) -> PathBuf {
    receipts_dir.join(format!(".{id}.json.tmp"))
}

/// The receipt of `id`, or why there is none.
pub fn read(receipts_dir: &Path, id: &str) -> ReceiptState {
    let path = path_of(receipts_dir, id);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return ReceiptState::Missing,
        Err(cause) => return ReceiptState::Unknown(format!("unreadable: {cause}")),
    };
    match Receipt::parse(&text) {
        Ok(receipt) if receipt.id == id => ReceiptState::Valid(receipt),
        Ok(receipt) => ReceiptState::Unknown(format!("belongs to `{}`", receipt.id)),
        Err(reason) => ReceiptState::Unknown(reason),
    }
}

/// Writes the receipt whole or not at all: a temp file next to it, then `rename`.
pub fn write(receipts_dir: &Path, receipt: &Receipt) -> io::Result<()> {
    fs::create_dir_all(receipts_dir)?;
    let target = path_of(receipts_dir, &receipt.id);
    let staging = temp_path_of(receipts_dir, &receipt.id);
    let mut text = serde_json::to_string_pretty(receipt).map_err(io::Error::other)?;
    text.push('\n');
    let mut file = File::create(&staging)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&staging, &target)
}

/// Relative paths of everything in `directory` that is not a directory, sorted, `/` separated.
pub(crate) fn list_files(directory: &Path) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    collect(directory, "", &mut found)?;
    found.sort();
    Ok(found)
}

fn collect(directory: &Path, prefix: &str, found: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), &format!("{name}/"), found)?;
        } else {
            found.push(name);
        }
    }
    Ok(())
}

/// The sha256, permission bits and size of a regular file; a symlink or device is refused.
pub(crate) fn fingerprint(path: &Path) -> io::Result<(String, u32, u64)> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; CHUNK_BYTES];
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok((
        hex_of(&hasher.finalize()),
        metadata.permissions().mode() & MODE_MASK,
        metadata.len(),
    ))
}

fn hex_of(digest: &[u8]) -> String {
    let mut text = String::new();
    for byte in digest {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The sha256 of bytes already read, as a receipt writes it.
pub(crate) fn digest_of(bytes: &[u8]) -> String {
    hex_of(&Sha256::digest(bytes))
}
