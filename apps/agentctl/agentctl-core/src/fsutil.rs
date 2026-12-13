//! Atomic, private file writes: a reader sees the old file or the new one,
//! never half of it, and nobody else on the machine can read either.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

const FILE_MODE: u32 = 0o600;
const DIR_MODE: u32 = 0o700;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Creates `directory` and its parents with mode 0700.
pub(crate) fn create_private_dir(directory: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(DIR_MODE)
        .create(directory)
}

/// Writes `data` to `path`: temp file in the same directory, fsync, rename,
/// fsync of the directory. The file is 0600.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    write_atomic_with_mode(path, data, FILE_MODE)
}

/// As `write_atomic`, with the file mode chosen by the caller: a file that
/// belongs to another program keeps the mode that program gave it.
pub fn write_atomic_with_mode(path: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("path has no parent directory"))?;
    create_private_dir(parent)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::other("path has no file name"))?
        .to_string_lossy();
    let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".{file_name}.{}.{sequence}.tmp",
        std::process::id()
    ));
    let written = write_temp(&temp, data, mode).and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
        return written;
    }
    File::open(parent)?.sync_all()
}

fn write_temp(temp: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(temp)?;
    file.write_all(data)?;
    file.sync_all()
}

/// Writes `value` as indented JSON with a final newline.
pub(crate) fn write_json(path: &Path, value: &Value) -> io::Result<()> {
    let mut text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

/// Reads JSON; a file that is not there is `None`, a broken one is an error
/// so that a damaged state is not silently replaced by an empty one.
pub(crate) fn read_json(path: &Path) -> io::Result<Option<Value>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
