//! Where the attempt record lives: one file in the user's runtime directory.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

/// What reading the record gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    /// No record: nothing was ever counted in this session.
    Missing,
    Found(Vec<u8>),
    /// There is something that cannot be read.
    Unreadable,
}

pub trait Store {
    fn load(&mut self) -> Loaded;
    fn save(&mut self, text: &str) -> io::Result<()>;
}

/// The record as a file of mode 0600, written to a sibling and renamed over it.
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Store for FileStore {
    fn load(&mut self) -> Loaded {
        match fs::read(&self.path) {
            Ok(bytes) => Loaded::Found(bytes),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Loaded::Missing,
            Err(_) => Loaded::Unreadable,
        }
    }

    fn save(&mut self, text: &str) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        let mut scratch = self.path.clone().into_os_string();
        scratch.push(".tmp");
        let scratch = PathBuf::from(scratch);
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&scratch)?;
        file.set_permissions(Permissions::from_mode(0o600))?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&scratch, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_record_is_private_and_reads_back_and_leaves_nothing_beside_it() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("rachi").join("lock-attempts.json");
        let mut store = FileStore::new(path.clone());
        assert_eq!(store.load(), Loaded::Missing);
        store.save("one\n").unwrap();
        store.save("two\n").unwrap();
        assert_eq!(store.load(), Loaded::Found(b"two\n".to_vec()));
        let mode =
            |target: &std::path::Path| fs::metadata(target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_path_that_is_a_directory_is_unreadable() {
        let root = tempfile::tempdir().unwrap();
        let mut store = FileStore::new(root.path().to_path_buf());
        assert_eq!(store.load(), Loaded::Unreadable);
    }
}
