//! The journal of rights a plugin service was denied (05.4, ADR-0041): what the doctor reads.
//!
//! One small file in the state directory of the user (`UserPaths::plugin_denials_file`), not memory:
//! the doctor is another process than the daemon that denies, and a denial matters after the login
//! it happened in. The file keeps the last [`LIMIT`] denials and is replaced whole through a temp
//! file and `rename`, so a reader never sees half of it and a plugin that asks all day cannot grow it.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use rustix::fs::{XattrFlags, fsetxattr};
use serde::{Deserialize, Serialize};

use crate::foreign::read_beneath;

/// How many denials the file keeps; the oldest go first.
pub const LIMIT: usize = 64;

const SCHEMA_VERSION: u32 = 1;

/// The id of the doctor finding for a plugin that asked for what it did not declare.
pub const PERMISSION_DENIED: &str = "plugin.permission_denied";

/// One refusal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Denial {
    pub plugin: String,
    /// `ipc:wm.window_action`, as in `details.right` of the error.
    pub right: String,
    /// Seconds since the Unix epoch.
    pub at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    schema_version: u32,
    denials: Vec<Denial>,
}

/// The denials of a user, newest last. A file that is absent or cannot be read is an empty journal.
pub fn read(file: &Path) -> Vec<Denial> {
    let parsed = fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<File>(&text).ok());
    parsed.map(|journal| journal.denials).unwrap_or_default()
}

/// Writes denials to one file, bounded by [`LIMIT`].
pub struct DenialJournal {
    file: PathBuf,
    limit: usize,
    writing: Mutex<()>,
}

impl DenialJournal {
    pub fn new(file: PathBuf) -> Self {
        Self::bounded(file, LIMIT)
    }

    pub fn bounded(file: PathBuf, limit: usize) -> Self {
        Self {
            file,
            limit,
            writing: Mutex::new(()),
        }
    }

    /// Adds one denial. Never fails the caller: a journal that cannot be written must not turn a
    /// refusal into something else.
    pub fn record(&self, plugin: &str, right: &str) {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let mut denials = read(&self.file);
        denials.push(Denial {
            plugin: plugin.to_owned(),
            right: right.to_owned(),
            at,
        });
        let surplus = denials.len().saturating_sub(self.limit);
        denials.drain(..surplus);
        let _ = self.write(denials);
    }

    fn write(&self, denials: Vec<Denial>) -> io::Result<()> {
        let text = serde_json::to_string(&File {
            schema_version: SCHEMA_VERSION,
            denials,
        })
        .map_err(io::Error::other)?;
        if let Some(directory) = self.file.parent() {
            fs::create_dir_all(directory)?;
        }
        let scratch = self.file.with_extension("json.tmp");
        fs::write(&scratch, text)?;
        fs::rename(&scratch, &self.file)
    }
}

/// The largest journal of one user a system daemon reads back or the doctor reads.
const SYSTEM_JOURNAL_BYTES: u64 = 256 * 1024;
/// A plugin name longer than this is cut in the journal: the name comes from a unit name, which
/// the plugin's user chose.
const NAME_BYTES: usize = 96;
const ACCESS_LIST: &str = "system.posix_acl_access";

/// The journals of a system daemon (ADR-0066 p. 4): one file per user, `<uid>.json`, in a
/// directory only root writes (`SystemPaths::plugin_denials_dir`).
///
/// Root never writes into a place a user owns, and the user never owns the journal: the file
/// stays root's, mode 0600, and an access list lets exactly that uid read it. Giving the file to
/// the user would let any program of the user rewrite it, and would need `CAP_CHOWN` in daemons
/// that keep no capability; a group would show it to everybody of that group. A file system
/// without access lists leaves the journal readable by root only.
pub struct SystemDenials {
    directory: PathBuf,
    limit: usize,
    writing: Mutex<()>,
}

/// The access list `u::rw-, u:<uid>:r--, g::---, m::r--, o::---` as the kernel stores it.
fn access_list_for(uid: u32) -> Vec<u8> {
    const VERSION: u32 = 2;
    const NOBODY: u32 = u32::MAX;
    const READ: u16 = 4;
    const WRITE: u16 = 2;
    let entries: [(u16, u16, u32); 5] = [
        (0x01, READ | WRITE, NOBODY),
        (0x02, READ, uid),
        (0x04, 0, NOBODY),
        (0x10, READ, NOBODY),
        (0x20, 0, NOBODY),
    ];
    let mut bytes = VERSION.to_le_bytes().to_vec();
    for (tag, permissions, id) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(permissions.to_le_bytes());
        bytes.extend(id.to_le_bytes());
    }
    bytes
}

fn own_uid() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// The denials system daemons journaled for `uid`, newest last; what the doctor of that user
/// reads. The file is trusted only as a regular file of root (or of the reader itself), reached
/// without a symbolic link, of a bounded size.
pub fn read_system(directory: &Path, uid: u32) -> Vec<Denial> {
    let name = format!("{uid}.json");
    read_beneath(
        directory,
        Path::new(&name),
        &[0, own_uid()],
        SYSTEM_JOURNAL_BYTES,
    )
    .ok()
    .and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok())
    .map(|journal| journal.denials)
    .unwrap_or_default()
}

fn shortened(name: &str) -> String {
    let mut end = name.len().min(NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_owned()
}

impl SystemDenials {
    pub fn new(directory: PathBuf) -> Self {
        Self::bounded(directory, LIMIT)
    }

    pub fn bounded(directory: PathBuf, limit: usize) -> Self {
        Self {
            directory,
            limit,
            writing: Mutex::new(()),
        }
    }

    /// Adds one denial to the journal of `uid`. Never fails the caller.
    pub fn record(&self, uid: u32, plugin: &str, right: &str) {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = self.append(uid, plugin, right);
    }

    fn append(&self, uid: u32, plugin: &str, right: &str) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(&self.directory)?;
        // Two daemons write here: the journal is read and replaced under one lock.
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(self.directory.join(".lock"))?;
        lock.lock()?;
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let mut denials = read_system(&self.directory, uid);
        denials.push(Denial {
            plugin: shortened(plugin),
            right: shortened(right),
            at,
        });
        let surplus = denials.len().saturating_sub(self.limit);
        denials.drain(..surplus);
        let text = serde_json::to_string(&File {
            schema_version: SCHEMA_VERSION,
            denials,
        })
        .map_err(io::Error::other)?;
        let scratch = self.directory.join(format!(".{uid}.json.tmp"));
        let _ = fs::remove_file(&scratch);
        // `create_new` is `O_EXCL`: a name somebody put there in between is not opened.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&scratch)?;
        file.write_all(text.as_bytes())?;
        // Without the list the journal stays root's alone: nothing is shown to anybody else.
        let _ = fsetxattr(
            &file,
            ACCESS_LIST,
            &access_list_for(uid),
            XattrFlags::empty(),
        );
        fs::rename(&scratch, self.directory.join(format!("{uid}.json")))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{MetadataExt, symlink};

    use super::*;

    /// Holds as root too: nothing here depends on who runs it.
    #[test]
    fn system_denials_are_kept_per_user_and_bounded() {
        let root = tempfile::tempdir().expect("tempdir");
        let directory = root
            .path()
            .canonicalize()
            .expect("canonical")
            .join("plugin-denials");
        let journal = SystemDenials::bounded(directory.clone(), 3);
        for number in 0..5 {
            journal.record(1000, "clock", &format!("polkit:org.rachi.x{number}"));
        }
        journal.record(1001, "other", "polkit:org.rachi.y");
        let kept = read_system(&directory, 1000);
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[0].right, "polkit:org.rachi.x2");
        assert!(kept.iter().all(|denial| denial.plugin == "clock"));
        let other = read_system(&directory, 1001);
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].plugin, "other");
        assert!(read_system(&directory, 1002).is_empty());
    }

    #[test]
    fn the_system_journal_is_for_root_and_that_user_only() {
        let root = tempfile::tempdir().expect("tempdir");
        let directory = root
            .path()
            .canonicalize()
            .expect("canonical")
            .join("plugin-denials");
        SystemDenials::new(directory.clone()).record(1000, "clock", "polkit:org.rachi.x");
        let file = directory.join("1000.json");
        let metadata = fs::symlink_metadata(&file).expect("the journal");
        assert!(metadata.is_file());
        assert_eq!(metadata.uid(), own_uid(), "the journal stays the daemon's");
        // With an access list the group bits show its mask: read for the named user, no more.
        assert_eq!(
            metadata.mode() & 0o777,
            0o640,
            "owner rw, the named user r, others nothing"
        );
        let opened = fs::File::open(&file).expect("open");
        let mut stored = vec![0_u8; 128];
        let length = rustix::fs::fgetxattr(&opened, ACCESS_LIST, &mut stored).expect("access list");
        assert_eq!(stored[..length], access_list_for(1000));
        // The list names the user in its second entry: tag 2, read, uid 1000.
        assert_eq!(stored[12..20], [2, 0, 4, 0, 0xe8, 0x03, 0, 0]);
        assert_eq!(
            fs::symlink_metadata(&directory).expect("directory").mode() & 0o777,
            0o755
        );
    }

    /// A link where the journal should be is neither read nor written through.
    #[test]
    fn a_linked_journal_is_replaced_not_followed() {
        let root = tempfile::tempdir().expect("tempdir");
        let base = root.path().canonicalize().expect("canonical");
        let directory = base.join("plugin-denials");
        fs::create_dir_all(&directory).expect("directory");
        let victim = base.join("victim");
        fs::write(&victim, "untouched").expect("victim");
        symlink(&victim, directory.join("1000.json")).expect("link");
        symlink(&victim, directory.join(".1000.json.tmp")).expect("link");
        assert!(read_system(&directory, 1000).is_empty());
        SystemDenials::new(directory.clone()).record(1000, "clock", "polkit:org.rachi.x");
        assert_eq!(fs::read_to_string(&victim).expect("victim"), "untouched");
        assert_eq!(read_system(&directory, 1000).len(), 1);
        assert!(
            fs::symlink_metadata(directory.join("1000.json"))
                .expect("journal")
                .is_file()
        );
    }

    #[test]
    fn a_long_name_is_cut_in_the_journal() {
        let root = tempfile::tempdir().expect("tempdir");
        let directory = root
            .path()
            .canonicalize()
            .expect("canonical")
            .join("plugin-denials");
        SystemDenials::new(directory.clone()).record(1000, &"é".repeat(400), "polkit:x");
        let kept = read_system(&directory, 1000);
        assert_eq!(kept[0].plugin, "é".repeat(48));
    }

    #[test]
    fn denial_is_journaled_and_bounded() {
        let directory = tempfile::tempdir().expect("tempdir");
        let file = directory.path().join("state").join("plugin-denials.json");
        let journal = DenialJournal::bounded(file.clone(), 3);
        for number in 0..5 {
            journal.record("clock", &format!("ipc:wm.window_action.{number}"));
        }
        let kept = read(&file);
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[0].right, "ipc:wm.window_action.2");
        assert_eq!(kept[2].right, "ipc:wm.window_action.4");
        assert!(kept.iter().all(|denial| denial.plugin == "clock"));
    }

    #[test]
    fn a_missing_or_broken_file_is_an_empty_journal() {
        let directory = tempfile::tempdir().expect("tempdir");
        let file = directory.path().join("plugin-denials.json");
        assert!(read(&file).is_empty());
        fs::write(&file, "{").expect("write");
        assert!(read(&file).is_empty());
    }
}
