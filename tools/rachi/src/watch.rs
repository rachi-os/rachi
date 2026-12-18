//! What a command tells the shell to watch (`watch` of `rachi theme show`, `rachi i18n show`, `rachi plugin
//! loads`). The shell runs the command again when a path of that list changes, and at no other time: nothing
//! asks again from time to time (M9 T83). A file that does not exist yet is therefore named by what will
//! appear first on the way to it.

use std::path::{Path, PathBuf};

/// `file` when it exists, else the first path on the way to it that does not: the file itself when its
/// directory exists, else the highest directory above it that is missing. A watch of a path that does not
/// exist is silent until that path appears (it hears nothing of the entries beside it), so the shell asks
/// again exactly when the file, or the next directory towards it, is made, and is then told the next path.
pub fn target(file: &Path) -> PathBuf {
    file.ancestors()
        .take_while(|path| !path.exists())
        .last()
        .unwrap_or(file)
        .to_path_buf()
}

/// The list as the answer prints it: the target of every file, each path once, in the order given.
pub fn list<'files>(files: impl IntoIterator<Item = &'files PathBuf>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for file in files {
        let path = target(file).display().to_string();
        if !found.contains(&path) {
            found.push(path);
        }
    }
    found
}
