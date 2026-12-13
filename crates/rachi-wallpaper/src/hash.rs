//! Streaming SHA-256 of a file.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use rachi_agent::AgentError;
use sha2::{Digest, Sha256};

use crate::error::io_failure;

const CHUNK_BYTES: usize = 64 * 1024;

/// The sha256 of the file as 64 lower-case hex digits, read in chunks.
pub fn sha256_file(path: &Path) -> Result<String, AgentError> {
    let mut file = File::open(path).map_err(|error| io_failure(path, error))?;
    sha256_reader(&mut file).map_err(|error| io_failure(path, error))
}

pub(crate) fn sha256_reader(reader: &mut impl Read) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; CHUNK_BYTES];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Lower-case hex of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_streams_a_file_larger_than_one_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big");
        let data = vec![7_u8; CHUNK_BYTES * 2 + 5];
        std::fs::write(&path, &data).unwrap();
        let direct = hex(&Sha256::digest(&data));
        assert_eq!(sha256_file(&path).unwrap(), direct);
    }

    #[test]
    fn sha256_of_a_missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(sha256_file(&dir.path().join("none")).is_err());
    }
}
