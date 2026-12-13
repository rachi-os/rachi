//! The package manager runs for `rachi adopt` with the hook that rebuilds the
//! initramfs turned off. The package `rachi` lays a file under
//! `usr/lib/initcpio`, which makes that hook rebuild every image on the boot
//! partition; a power cut while it writes leaves the machine without an image
//! that boots. An adopted machine does not use what the file adds, so its
//! images need no rebuild, on apply nor on undo.

use std::path::Path;

use rachi_host::Host;
use rachi_paths::SystemPaths;

use crate::error::Result;
use crate::record::Record;

/// The hook of `mkinitcpio` that rebuilds the images after a transaction.
pub const INITRAMFS_HOOK: &str = "90-mkinitcpio-install.hook";

const MASK_DIR: &str = "pacman-hooks";

/// The arguments that give the package manager the administrator's hooks,
/// when that directory is there (the package manager refuses one that is
/// not, and a fresh Arch has none), and after them a directory of the record
/// where the initramfs hook is a link to the null device: a later directory
/// wins over the system's. That directory is made when it is not there yet.
pub(crate) fn hook_arguments(
    host: &mut dyn Host,
    record: &Record,
    paths: &SystemPaths,
) -> Result<Vec<String>> {
    let mask = record.dir().join(MASK_DIR);
    let hook = mask.join(INITRAMFS_HOOK);
    if !host.exists(&hook)? {
        host.create_dir(&mask)?;
        let null = paths.null_device();
        let argv = [
            "ln",
            "--symbolic",
            "--force",
            &null.to_string_lossy(),
            &hook.to_string_lossy(),
        ];
        host.run(&argv, None)?.checked(&argv)?;
    }
    let mut arguments = Vec::new();
    let administrator = paths.package_manager_user_hooks_dir();
    if host.exists(&administrator)? {
        arguments.extend(["--hookdir".to_owned(), directory(&administrator)]);
    }
    arguments.extend(["--hookdir".to_owned(), directory(&mask)]);
    Ok(arguments)
}

/// The package manager takes a hook directory with its trailing slash.
fn directory(path: &Path) -> String {
    format!("{}/", path.display())
}
