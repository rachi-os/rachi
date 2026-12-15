//! The decision of a system daemon (ADR-0066): may this caller of the system bus use this right?
//!
//! A system daemon serves every user, so nothing here is fixed at start:
//!
//! - the caller is a pid and a uid, both said by the bus ([`Caller`]);
//! - the control group of the pid says whether it is a plugin service, which plugin, and whose
//!   service manager runs it. A plugin unit that is not under `user@<uid>.service` of the caller's
//!   own uid is refused: a process and the unit it sits in belong to different users, and nobody
//!   can say whose manifest speaks for it;
//! - the plugin is looked for in the system place, then in the place of that user. The home
//!   directory comes from the user database ([`Homes`]), never from the message or the
//!   environment, and the places under it are the standard ones (`UserPaths::of_home`);
//! - the files of the user are read as somebody else's ([`crate::foreign`]): two files per
//!   decision, the manifest and the receipt, each bounded. The manifest counts only when the
//!   receipt of the same id names its size and sha256;
//! - whatever cannot be read gives no right, and the refusal is journaled per user
//!   ([`SystemDenials`]).
//!
//! Nothing is cached: a decision reads the plugin it is about and no other, so a right is known
//! (or gone) at the next call, one user can never be answered from the files of another, and no
//! memory grows with the number of users or plugins. Asking polkit costs far more than two small
//! reads.
//!
//! The limit of v1.0 stays as ADR-0066 says: the files belong to the user, and another program
//! of that user can write a right into them. The gate only takes away; polkit is asked after it.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use rachi_paths::{SystemPaths, UserPaths, home_in_database};

use crate::admission::{denied, unidentified};
use crate::denials::SystemDenials;
use crate::foreign::{Unread, read_beneath};
use crate::gate::{Allowlist, Right};
use crate::identity::{PluginUnit, Resolver};
use crate::install::check_id;
use crate::manifest::Manifest;
use crate::receipt::{Receipt, digest_of};

/// The largest manifest and the largest receipt a daemon reads.
pub const FILE_BYTES: u64 = 1024 * 1024;
/// The user database is the system's own file, but it is read with a bound all the same.
const DATABASE_BYTES: u64 = 8 * 1024 * 1024;
const ROOT: u32 = 0;
const MANIFEST: &str = "manifest.json";

/// Who called, as the bus says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caller {
    pub pid: u32,
    pub uid: u32,
}

/// Where a user lives.
pub trait Homes {
    /// `None` for a user without a home directory the system knows.
    fn home_of(&self, uid: u32) -> Option<PathBuf>;
}

/// The local user database (`SystemPaths::user_database`), read at every question. A user it does
/// not list (systemd-homed, a directory service) has no home here, and so no plugins of their own.
pub struct DatabaseHomes {
    paths: SystemPaths,
}

impl DatabaseHomes {
    pub fn new(paths: SystemPaths) -> Self {
        Self { paths }
    }
}

impl Homes for DatabaseHomes {
    fn home_of(&self, uid: u32) -> Option<PathBuf> {
        let mut text = String::new();
        File::open(self.paths.user_database())
            .ok()?
            .take(DATABASE_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        home_in_database(&text, uid)
    }
}

/// What a place holds for one plugin id.
enum Found {
    /// No such plugin there: the next place is asked.
    Absent,
    /// Something is there and cannot be trusted: the plugin has no rights.
    Unusable,
    Usable(Box<Manifest>),
}

/// One place seen as two bases and the path of the plugin below each.
struct Place<'place> {
    plugins: &'place Path,
    receipts: &'place Path,
    owners: [u32; 2],
}

impl Place<'_> {
    fn find(&self, id: &str) -> Found {
        let manifest = Path::new(id).join(MANIFEST);
        let manifest = match read_beneath(self.plugins, &manifest, &self.owners, FILE_BYTES) {
            Ok(bytes) => bytes,
            Err(Unread::Missing) => return Found::Absent,
            Err(_) => return Found::Unusable,
        };
        self.vouched(id, &manifest)
            .map_or(Found::Unusable, Found::Usable)
    }

    /// The manifest, when the receipt of `id` names exactly these bytes.
    fn vouched(&self, id: &str, manifest: &[u8]) -> Option<Box<Manifest>> {
        let name = format!("{id}.json");
        let receipt =
            read_beneath(self.receipts, Path::new(&name), &self.owners, FILE_BYTES).ok()?;
        let receipt = Receipt::parse(std::str::from_utf8(&receipt).ok()?).ok()?;
        let listed = receipt.files.iter().find(|entry| entry.path == MANIFEST)?;
        let same = receipt.id == id
            && listed.size == manifest.len() as u64
            && listed.sha256 == digest_of(manifest);
        let manifest = Manifest::parse(std::str::from_utf8(manifest).ok()?).ok()?;
        (same && manifest.id == id).then(|| Box::new(manifest))
    }
}

pub struct SystemAdmission<R, H> {
    resolver: R,
    homes: H,
    system: SystemPaths,
    /// The uid the daemon runs as: root on a system, the tester in a test. Files of the system
    /// place belong to it or to root.
    own_uid: u32,
    journal: SystemDenials,
}

impl<R: Resolver, H: Homes> SystemAdmission<R, H> {
    /// `system` is where the system plugins and the journals are; the control groups are the
    /// resolver's business.
    pub fn new(resolver: R, homes: H, system: SystemPaths) -> Self {
        let journal = SystemDenials::new(system.plugin_denials_dir());
        Self {
            resolver,
            homes,
            system,
            own_uid: rustix::process::geteuid().as_raw(),
            journal,
        }
    }

    fn manifest_of(&self, uid: u32, id: &str) -> Option<Box<Manifest>> {
        let system = Place {
            plugins: &self.system.plugins_dir(),
            receipts: &self.system.plugin_receipts_dir(),
            owners: [ROOT, self.own_uid],
        };
        match system.find(id) {
            Found::Usable(manifest) => return Some(manifest),
            Found::Unusable => return None,
            Found::Absent => {}
        }
        let home = self.homes.home_of(uid)?;
        let user = UserPaths::of_home(&home)?;
        let place = Place {
            plugins: &user.plugins_dir(),
            receipts: &user.plugin_receipts_dir(),
            owners: [ROOT, uid],
        };
        match place.find(id) {
            Found::Usable(manifest) => Some(manifest),
            Found::Unusable | Found::Absent => None,
        }
    }

    fn declared(&self, uid: u32, id: &str, right: &Right) -> bool {
        // An id that is not a plugin id never becomes a path.
        check_id(id).is_ok()
            && self
                .manifest_of(uid, id)
                .is_some_and(|manifest| Allowlist::from_manifests([&*manifest]).allows(id, right))
    }

    /// `Ok` for a caller that is not a plugin service or whose plugin declared `right`; else
    /// `auth.required` (code 3), journaled for the caller's uid when there is a plugin to name.
    pub fn admit(&self, caller: Caller, right: &Right) -> Result<(), AgentError> {
        let Some(groups) = self.resolver.cgroup_of(caller.pid) else {
            return Err(unidentified(right));
        };
        let Some(unit) = PluginUnit::of_groups(&groups) else {
            return Ok(());
        };
        if unit.owner == Some(caller.uid) && self.declared(caller.uid, &unit.id, right) {
            return Ok(());
        }
        self.journal.record(caller.uid, &unit.id, &right.label());
        let refusal = denied(&unit.id, right);
        Err(if unit.owner == Some(caller.uid) {
            refusal
        } else {
            refusal.detail("reason", "unit_of_another_user")
        })
    }
}
