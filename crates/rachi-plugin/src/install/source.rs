//! What «only packages from our repositories» means in v1.0 (ADR-0038, 05.3).
//!
//! Our packages are signed with the channel key and checked by the package manager, which then
//! lays each plugin out as a directory of its own in `SystemPaths::plugin_packages_dir`. Nothing
//! else puts files there, so the install needs no signature or catalog of its own: a source is
//! ours when, with every symlink and `..` resolved, it is a direct child of that directory. Any
//! other path, a symlink out of it, a nested directory or the directory itself is foreign. A
//! catalog, a URL or a path elsewhere is the work of the later milestone.

use std::path::Path;

use super::InstallError;

/// Refuses a source that is not a plugin directory of the packages directory `packages_dir`.
pub fn check_source(source: &Path, packages_dir: &Path) -> Result<(), InstallError> {
    let foreign = || InstallError::SourceForeign {
        source: source.display().to_string(),
        allowed: packages_dir.display().to_string(),
    };
    let resolved = source.canonicalize().map_err(|_| foreign())?;
    let allowed = packages_dir.canonicalize().map_err(|_| foreign())?;
    if resolved.parent() == Some(allowed.as_path()) {
        Ok(())
    } else {
        Err(foreign())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_child_of_the_packages_directory_is_ours() {
        let temp = tempfile::tempdir().unwrap();
        let packages = temp.path().join("packages");
        fs::create_dir_all(packages.join("a.clock")).unwrap();
        assert!(check_source(&packages.join("a.clock"), &packages).is_ok());
    }

    #[test]
    fn anything_else_is_foreign() {
        let temp = tempfile::tempdir().unwrap();
        let packages = temp.path().join("packages");
        fs::create_dir_all(packages.join("a.clock/nested")).unwrap();
        fs::create_dir_all(temp.path().join("elsewhere")).unwrap();
        symlink(temp.path().join("elsewhere"), packages.join("escape")).unwrap();
        let foreign = [
            temp.path().join("elsewhere"),
            temp.path().join("missing"),
            packages.clone(),
            packages.join("a.clock/nested"),
            packages.join("escape"),
            packages.join("a.clock/../../elsewhere"),
        ];
        for source in foreign {
            assert!(
                matches!(
                    check_source(&source, &packages),
                    Err(InstallError::SourceForeign { .. })
                ),
                "{}",
                source.display()
            );
        }
    }
}
