//! Writes that never leave a partial file: the bytes go to `<name>.part`, then one rename.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::{hash_mismatch, io_failure};
use crate::hash::hex;

const CHUNK_BYTES: usize = 64 * 1024;

fn part_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

fn create_parent(path: &Path) -> Result<(), AgentError> {
    match path.parent() {
        Some(parent) => fs::create_dir_all(parent).map_err(|error| io_failure(parent, error)),
        None => Ok(()),
    }
}

/// The JSON of `path`, or `None` when the file is missing or not JSON (the Python tool's `read_json`).
pub fn read_json_lenient(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Writes `value` as JSON (two-space indent, UTF-8 as is, trailing newline), as the Python tool did.
pub fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<(), AgentError> {
    let mut text = serde_json::to_string_pretty(value).map_err(AgentError::internal)?;
    text.push('\n');
    write_text_atomic(path, &text)
}

/// Writes `text` to `path` through `<path>.part`, creating the folder; no reader sees half of it.
pub fn write_text_atomic(path: &Path, text: &str) -> Result<(), AgentError> {
    create_parent(path)?;
    let part = part_path(path);
    fs::write(&part, text).map_err(|error| io_failure(&part, error))?;
    fs::rename(&part, path).map_err(|error| {
        let _ = fs::remove_file(&part);
        io_failure(path, error)
    })
}

/// Streams `reader` to `path` through `<path>.part`, hashing on the way, and returns the sha256.
///
/// When `expected` is given and differs, the part file is removed, `path` is not touched and the
/// error is `wallpaper.hash_mismatch`.
pub fn store_download(
    reader: &mut impl Read,
    path: &Path,
    expected: Option<&str>,
) -> Result<String, AgentError> {
    create_parent(path)?;
    let part = part_path(path);
    let outcome = copy_hashed(reader, &part);
    let actual = match outcome {
        Ok(actual) => actual,
        Err(error) => {
            let _ = fs::remove_file(&part);
            return Err(io_failure(&part, error));
        }
    };
    if let Some(wanted) = expected
        && !wanted.eq_ignore_ascii_case(&actual)
    {
        let _ = fs::remove_file(&part);
        return Err(hash_mismatch(path, wanted, &actual));
    }
    fs::rename(&part, path).map_err(|error| {
        let _ = fs::remove_file(&part);
        io_failure(path, error)
    })?;
    Ok(actual)
}

fn copy_hashed(reader: &mut impl Read, part: &Path) -> std::io::Result<String> {
    let mut file = File::create(part)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; CHUNK_BYTES];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        file.write_all(&chunk[..read])?;
    }
    file.sync_all()?;
    Ok(hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use serde_json::json;

    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        found
    }

    #[test]
    fn atomic_write_leaves_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep").join("meta.json");
        write_json_atomic(&path, &json!({"source": "old", "width": 320})).unwrap();
        write_json_atomic(&path, &json!({"source": "new", "title": "Тихое озеро"})).unwrap();
        assert_eq!(names(path.parent().unwrap()), ["meta.json"]);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("}\n"));
        assert!(text.contains("Тихое озеро"));
        assert!(text.contains("\n  \"source\": \"new\""));
    }

    #[test]
    fn failed_write_keeps_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("meta.json");
        write_json_atomic(&path, &json!({"v": 1})).unwrap();
        fs::create_dir(part_path(&path)).unwrap();
        assert!(write_json_atomic(&path, &json!({"v": 2})).is_err());
        assert!(fs::read_to_string(&path).unwrap().contains("\"v\": 1"));
    }

    #[test]
    fn download_goes_through_part_and_returns_the_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aa").join("image.jpg");
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let actual = store_download(&mut Cursor::new(b"abc"), &path, Some(sha)).unwrap();
        assert_eq!(actual, sha);
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        assert_eq!(names(path.parent().unwrap()), ["image.jpg"]);
    }

    #[test]
    fn download_with_wrong_hash_is_thrown_away() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("image.jpg");
        let error = store_download(&mut Cursor::new(b"abc"), &path, Some("00")).unwrap_err();
        assert_eq!(error.id(), "wallpaper.hash_mismatch");
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn download_that_breaks_midway_leaves_nothing() {
        struct Broken(bool);
        impl Read for Broken {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                if self.0 {
                    return Err(std::io::Error::other("connection reset"));
                }
                self.0 = true;
                buffer[..3].copy_from_slice(b"abc");
                Ok(3)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("image.jpg");
        assert!(store_download(&mut Broken(false), &path, None).is_err());
        assert!(names(dir.path()).is_empty());
    }
}
