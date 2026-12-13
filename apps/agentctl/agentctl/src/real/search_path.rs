//! Finding a program on a `PATH` text that is given, never on the process's own.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// `program` as it is when it has a slash, else the first executable file of that name in
/// the folders of `path`. `None` when there is none.
pub fn find_program(program: &str, path: &str) -> Option<PathBuf> {
    if program.contains('/') {
        return Some(PathBuf::from(program));
    }
    std::env::split_paths(path)
        .map(|folder| folder.join(program))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}
