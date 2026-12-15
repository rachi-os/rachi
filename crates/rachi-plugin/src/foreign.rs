//! Reading a file somebody else may have written: how a root daemon reads the plugin files of a
//! user (ADR-0066 p. 3).
//!
//! Everything is decided on open files, never by looking at a path and opening it afterwards:
//!
//! - the path is walked one name at a time, each opened in the directory opened before it and
//!   without following a symbolic link (`O_NOFOLLOW`): a link at *any* step, in the base or below
//!   it, ends the walk. Only plain names are accepted, so there is no way up;
//! - below the base the walk may not cross onto another mount (the mount id of every step is that
//!   of the base): a file system the user mounted there is not asked anything;
//! - the open does not block on a FIFO (`O_NONBLOCK`) and takes no terminal (`O_NOCTTY`);
//! - the opened file is then asked what it is (`fstat` of the descriptor): a regular file, owned by
//!   one of the expected uids, not larger than the limit. A hard link to a file of another user
//!   fails here;
//! - at most `limit + 1` bytes are read, whatever the file grew to after the `fstat`.
//!
//! `openat2` would do the walk in one call, but a unit with `RestrictSUIDSGID=yes` has no
//! `openat2`: systemd answers `ENOSYS`, and every plugin would be refused. The hardening of the
//! unit is worth more than the shorter code.

use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Component, Path};

use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, StatxFlags, fstat, openat, statx};
use rustix::io::Errno;

/// Why a file was not read. None of it carries bytes of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// No such file, or no such directory on the way.
    Missing,
    /// A symbolic link on the way, a step out of the base or onto another mount.
    Path,
    NotRegular,
    /// The file belongs to somebody who is not expected to write it.
    Owner,
    TooLarge,
    /// Anything else the kernel said (no permission, an I/O error, a kernel without mount ids).
    Io,
}

fn unread(cause: Errno) -> Unread {
    match cause {
        Errno::NOENT | Errno::NOTDIR => Unread::Missing,
        Errno::LOOP | Errno::XDEV => Unread::Path,
        _ => Unread::Io,
    }
}

/// The directory `name` in `parent`, not through a link. `O_PATH` without `O_DIRECTORY`: with it a
/// link and a plain file give the same error, and a link must not pass for «nothing there».
fn step(parent: impl AsFd, name: &Path) -> Result<OwnedFd, Unread> {
    let opened = openat(
        parent,
        name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(unread)?;
    match FileType::from_raw_mode(fstat(&opened).map_err(unread)?.st_mode) {
        FileType::Directory => Ok(opened),
        FileType::Symlink => Err(Unread::Path),
        _ => Err(Unread::Missing),
    }
}

fn mount_of(opened: impl AsFd) -> Result<u64, Unread> {
    let status = statx(opened, "", AtFlags::EMPTY_PATH, StatxFlags::MNT_ID).map_err(unread)?;
    if status.stx_mask & StatxFlags::MNT_ID.bits() == 0 {
        return Err(Unread::Io);
    }
    Ok(status.stx_mnt_id)
}

/// The plain names of `path`; anything else (`..`, a root in the middle) is no path to walk.
fn names_of(path: &Path) -> Result<Vec<&Path>, Unread> {
    path.components()
        .map(|component| match component {
            Component::Normal(name) => Ok(Path::new(name)),
            _ => Err(Unread::Path),
        })
        .collect()
}

/// The bytes of `relative` under `base`, by the rules of the module. `base` is an absolute path the
/// caller took from a trusted place (the user database, `rachi-paths`); `relative` has no leading
/// `/`.
pub fn read_beneath(
    base: &Path,
    relative: &Path,
    owners: &[u32],
    limit: u64,
) -> Result<Vec<u8>, Unread> {
    let root = Path::new(Component::RootDir.as_os_str());
    let below_root = base.strip_prefix(root).map_err(|_| Unread::Path)?;
    let names = names_of(relative)?;
    let (file, directories) = names.split_last().ok_or(Unread::Path)?;

    let mut directory = step(CWD, root)?;
    for name in names_of(below_root)? {
        directory = step(&directory, name)?;
    }
    let mount = mount_of(&directory)?;
    for name in directories {
        directory = step(&directory, name)?;
        if mount_of(&directory)? != mount {
            return Err(Unread::Path);
        }
    }
    let opened = openat(
        &directory,
        *file,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(unread)?;
    if mount_of(&opened)? != mount {
        return Err(Unread::Path);
    }
    let status = fstat(&opened).map_err(unread)?;
    if FileType::from_raw_mode(status.st_mode) != FileType::RegularFile {
        return Err(Unread::NotRegular);
    }
    if !owners.contains(&status.st_uid) {
        return Err(Unread::Owner);
    }
    if u64::try_from(status.st_size).map_or(true, |size| size > limit) {
        return Err(Unread::TooLarge);
    }
    let mut bytes = Vec::new();
    File::from(opened)
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| Unread::Io)?;
    if bytes.len() as u64 > limit {
        return Err(Unread::TooLarge);
    }
    Ok(bytes)
}

#[cfg(test)]
pub(crate) mod testing {
    use std::fs;
    use std::os::unix::fs::{MetadataExt, chown};
    use std::path::Path;

    /// A uid that is not root, not the test's own and not `claimed`: a stranger.
    pub(crate) const STRANGER: u32 = 54_321;

    pub(crate) fn owner_of(path: &Path) -> u32 {
        fs::symlink_metadata(path).expect("metadata").uid()
    }

    pub(crate) fn runs_as_root() -> bool {
        rustix::process::geteuid().is_root()
    }

    /// Gives `path` to `uid`, which only root can do; says whether it did.
    pub(crate) fn give_to(path: &Path, uid: u32) -> bool {
        runs_as_root() && chown(path, Some(uid), None).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::testing::{STRANGER, give_to, owner_of, runs_as_root};
    use super::*;

    const LIMIT: u64 = 64;

    struct Home {
        _keep: tempfile::TempDir,
        base: PathBuf,
        own: u32,
    }

    fn home() -> Home {
        let keep = tempfile::tempdir().expect("tempdir");
        // The temporary directory itself may be reached through a link (a linked /tmp).
        let base = keep.path().canonicalize().expect("canonical").join("home");
        fs::create_dir_all(base.join("plugins/clock")).expect("directories");
        fs::write(base.join("plugins/clock/manifest.json"), b"{}").expect("manifest");
        let own = owner_of(&base);
        Home {
            _keep: keep,
            base,
            own,
        }
    }

    fn read(home: &Home, relative: &str) -> Result<Vec<u8>, Unread> {
        read_beneath(&home.base, Path::new(relative), &[home.own], LIMIT)
    }

    #[test]
    fn a_plain_file_is_read() {
        let home = home();
        assert_eq!(
            read(&home, "plugins/clock/manifest.json"),
            Ok(b"{}".to_vec())
        );
        assert_eq!(
            read(&home, "plugins/none/manifest.json"),
            Err(Unread::Missing)
        );
        assert_eq!(
            read(&home, "plugins/clock/manifest.json/x"),
            Err(Unread::Missing)
        );
    }

    #[test]
    fn a_symlink_at_any_step_is_not_followed() {
        let home = home();
        let elsewhere = home.base.parent().expect("parent").join("elsewhere");
        fs::create_dir_all(elsewhere.join("clock")).expect("elsewhere");
        fs::write(elsewhere.join("clock/manifest.json"), b"{}").expect("file");
        fs::write(elsewhere.join("secret"), b"{}").expect("file");
        // The file itself.
        symlink(
            elsewhere.join("secret"),
            home.base.join("plugins/clock/link.json"),
        )
        .expect("link");
        assert_eq!(read(&home, "plugins/clock/link.json"), Err(Unread::Path));
        // A relative link that stays inside the base is a link all the same.
        symlink("manifest.json", home.base.join("plugins/clock/near.json")).expect("link");
        assert_eq!(read(&home, "plugins/clock/near.json"), Err(Unread::Path));
        // A directory in the middle.
        symlink(elsewhere.join("clock"), home.base.join("plugins/linked")).expect("link");
        assert_eq!(
            read(&home, "plugins/linked/manifest.json"),
            Err(Unread::Path)
        );
        // The base itself, and a step above it.
        let linked_home = home.base.with_file_name("linked-home");
        symlink(&home.base, &linked_home).expect("link");
        let through = |base: &Path| {
            read_beneath(
                base,
                Path::new("plugins/clock/manifest.json"),
                &[home.own],
                LIMIT,
            )
        };
        assert_eq!(through(&linked_home), Err(Unread::Path));
        let linked_parent = home.base.parent().expect("parent").join("linked-parent");
        symlink(home.base.parent().expect("parent"), &linked_parent).expect("link");
        assert_eq!(through(&linked_parent.join("home")), Err(Unread::Path));
        // The subject is alive: the same file is read when nothing is linked.
        assert_eq!(through(&home.base), Ok(b"{}".to_vec()));
    }

    #[test]
    fn the_path_does_not_leave_the_base() {
        let home = home();
        fs::write(home.base.with_file_name("outside.json"), b"{}").expect("file");
        assert_eq!(read(&home, "../outside.json"), Err(Unread::Path));
        assert_eq!(read(&home, "plugins/../../outside.json"), Err(Unread::Path));
        let absolute = home.base.with_file_name("outside.json");
        assert_eq!(
            read_beneath(&home.base, &absolute, &[home.own], LIMIT),
            Err(Unread::Path)
        );
    }

    /// A FIFO nobody writes to would hold a plain `open` for ever.
    #[test]
    fn a_fifo_is_refused_without_waiting() {
        let home = home();
        let fifo = home.base.join("plugins/clock/fifo.json");
        rustix::fs::mknodat(CWD, &fifo, FileType::Fifo, Mode::from_raw_mode(0o644), 0)
            .expect("mkfifo");
        let (done, waited) = mpsc::channel();
        let base = home.base.clone();
        let own = home.own;
        thread::spawn(move || {
            let outcome = read_beneath(&base, Path::new("plugins/clock/fifo.json"), &[own], LIMIT);
            let _ = done.send(outcome);
        });
        let outcome = waited
            .recv_timeout(Duration::from_secs(5))
            .expect("the read of a FIFO does not wait");
        assert_eq!(outcome, Err(Unread::NotRegular));
        assert_eq!(read(&home, "plugins/clock"), Err(Unread::NotRegular));
    }

    #[test]
    fn a_file_past_the_limit_is_not_read() {
        let home = home();
        let file = home.base.join("plugins/clock/manifest.json");
        fs::write(&file, vec![b' '; LIMIT as usize]).expect("write");
        assert_eq!(
            read(&home, "plugins/clock/manifest.json").map(|bytes| bytes.len() as u64),
            Ok(LIMIT)
        );
        fs::write(&file, vec![b' '; LIMIT as usize + 1]).expect("write");
        assert_eq!(
            read(&home, "plugins/clock/manifest.json"),
            Err(Unread::TooLarge)
        );
        // A sparse file of 1 TiB costs nothing to make and must cost nothing to refuse.
        let huge = fs::File::create(home.base.join("plugins/clock/huge.json")).expect("create");
        huge.set_len(1 << 40).expect("sparse");
        assert_eq!(
            read(&home, "plugins/clock/huge.json"),
            Err(Unread::TooLarge)
        );
    }

    /// Holds as root too: the file is given to a stranger when the test may do so, and else the
    /// expected owner is somebody the file does not belong to.
    #[test]
    fn a_file_of_another_user_is_refused() {
        let home = home();
        let relative = Path::new("plugins/clock/manifest.json");
        let file = home.base.join(relative);
        assert_eq!(
            read_beneath(&home.base, relative, &[home.own], LIMIT),
            Ok(b"{}".to_vec())
        );
        let expected = if give_to(&file, STRANGER) {
            [0, STRANGER + 1]
        } else {
            assert!(!runs_as_root(), "root could not give a file away");
            [0, home.own + 1]
        };
        assert_ne!(owner_of(&file), 0);
        assert_eq!(
            read_beneath(&home.base, relative, &expected, LIMIT),
            Err(Unread::Owner)
        );
        // A hard link to it is the same file.
        let linked = home.base.join("plugins/clock/hard.json");
        fs::hard_link(&file, &linked).expect("hard link");
        assert_eq!(
            read_beneath(
                &home.base,
                Path::new("plugins/clock/hard.json"),
                &expected,
                LIMIT
            ),
            Err(Unread::Owner)
        );
    }
}
