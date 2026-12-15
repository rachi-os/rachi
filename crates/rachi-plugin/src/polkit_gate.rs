//! The gate of the system bus: a plugin service gets only the polkit actions its manifest declares
//! (ADR-0041 p. 2, ADR-0066 p. 1).
//!
//! [`GatedAuthority`] wraps an [`Authority`]; every service with polkit actions puts it where it
//! had `SystemAuthority` ([`system_authority`] makes the real one). For a caller that is a plugin
//! service (the bus says the pid and the uid, [`SystemAdmission`] says the plugin and reads its
//! manifest) the action must be declared *before* polkit is asked; else `auth.required` (code 3)
//! with `details.plugin` and `details.right` (`polkit:<action>`), journaled for that user. Any
//! other caller goes straight to polkit. A caller the bus cannot name is refused the same way:
//! nobody can say that it is not a plugin.
//!
//! It lives here, not in `rachi-dbus`: the rights, the identity and the journal are this crate's.

use rachi_agent::{AgentError, ids};
use rachi_dbus::callers::{BusCallers, Callers};
use rachi_dbus::polkit::{Answer, Authority, Question, SystemAuthority};
use rachi_paths::SystemPaths;
use zbus::Connection;

use crate::gate::Right;
use crate::identity::{ProcResolver, Resolver};
use crate::system_admission::{Caller, DatabaseHomes, Homes, SystemAdmission};

pub struct GatedAuthority<A, C, R, H> {
    inner: A,
    callers: C,
    admission: SystemAdmission<R, H>,
}

/// What a system daemon asks instead of polkit itself.
pub type SystemGatedAuthority =
    GatedAuthority<SystemAuthority, BusCallers, ProcResolver, DatabaseHomes>;

/// The gate of a real system daemon over its connection to the system bus: the real polkit, the
/// bus's word about the caller, the plugins and journals under `paths`. The control groups and
/// the user database are always the running system's.
pub fn system_authority(connection: &Connection, paths: &SystemPaths) -> SystemGatedAuthority {
    let real = SystemPaths::default();
    GatedAuthority::new(
        SystemAuthority::new(connection.clone()),
        BusCallers::new(connection.clone()),
        SystemAdmission::new(
            ProcResolver::new(real.clone()),
            DatabaseHomes::new(real),
            paths.clone(),
        ),
    )
}

impl<A, C, R, H> GatedAuthority<A, C, R, H> {
    pub fn new(inner: A, callers: C, admission: SystemAdmission<R, H>) -> Self {
        Self {
            inner,
            callers,
            admission,
        }
    }
}

impl<A, C, R, H> Authority for GatedAuthority<A, C, R, H>
where
    A: Authority + Sync,
    C: Callers + Sync,
    R: Resolver + Send + Sync,
    H: Homes + Send + Sync,
{
    async fn check(&self, question: &Question) -> Result<Answer, AgentError> {
        let right = Right::Polkit(question.action.clone());
        let Ok(peer) = self.callers.peer_of(&question.caller).await else {
            return Err(AgentError::new(
                ids::AUTH_REQUIRED,
                format!(
                    "the bus does not say who asked for {}, so the caller cannot be told from a plugin service",
                    right.label()
                ),
            )
            .detail("right", right.label()));
        };
        let caller = Caller {
            pid: peer.pid,
            uid: peer.uid,
        };
        self.admission.admit(caller, &right)?;
        self.inner.check(question).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    use rachi_dbus::callers::BusPeer;
    use rachi_dbus::polkit::FakeAuthority;
    use rachi_paths::UserPaths;

    use super::*;
    use crate::denials;
    use crate::foreign::testing::{STRANGER, give_to, owner_of, runs_as_root};
    use crate::receipt::{self, Receipt};

    const ACTION: &str = "org.rachi.test.plugin";
    const PLUGIN: &str = ":1.1";
    const PERSON: &str = ":1.2";
    const PLUGIN_PID: u32 = 10;
    const PERSON_PID: u32 = 20;

    type Gated = GatedAuthority<FakeAuthority, FakeCallers, FakeResolver, FakeHomes>;

    struct FakeResolver(HashMap<u32, String>);

    impl Resolver for FakeResolver {
        fn cgroup_of(&self, pid: u32) -> Option<String> {
            self.0.get(&pid).cloned()
        }
    }

    struct FakeCallers(HashMap<String, BusPeer>);

    impl Callers for FakeCallers {
        async fn peer_of(&self, caller: &str) -> Result<BusPeer, AgentError> {
            self.0
                .get(caller)
                .copied()
                .ok_or_else(|| AgentError::internal("unknown caller"))
        }
    }

    struct FakeHomes(HashMap<u32, PathBuf>);

    impl Homes for FakeHomes {
        fn home_of(&self, uid: u32) -> Option<PathBuf> {
            self.0.get(&uid).cloned()
        }
    }

    /// A machine in a temporary directory: a system root, homes, callers.
    struct World {
        _keep: tempfile::TempDir,
        root: PathBuf,
        /// Who the test runs as: the files it writes are this user's, so this is the one uid whose
        /// home can hold a usable plugin (as root, the files are root's and that is trusted).
        own: u32,
        homes: HashMap<u32, PathBuf>,
        groups: HashMap<u32, String>,
        callers: HashMap<String, BusPeer>,
    }

    fn manifest_text(id: &str, permissions: &str) -> String {
        format!(
            r#"{{"schemaVersion":1,"id":"{id}","version":"1.0.0","api":"1","kinds":[],"permissions":{permissions}}}"#
        )
    }

    fn rights(actions: &[&str]) -> String {
        format!(r#"{{"polkit":{}}}"#, serde_json::json!(actions))
    }

    fn install_into(plugins_dir: &Path, receipts_dir: &Path, id: &str, permissions: &str) {
        let directory = plugins_dir.join(id);
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("manifest.json"),
            manifest_text(id, permissions),
        )
        .unwrap();
        let receipt = Receipt::of_directory(id, "1.0.0", &directory, vec![]).unwrap();
        receipt::write(receipts_dir, &receipt).unwrap();
    }

    fn unit_of(uid: u32, plugin: &str) -> String {
        format!(
            "0::/user.slice/user-{uid}.slice/user@{uid}.service/app.slice/rachi-plugin@{plugin}.service\n"
        )
    }

    impl World {
        /// One user (the tester's uid) whose service of plugin `clock` is `:1.1`, and a person
        /// of the same uid outside any plugin unit, `:1.2`.
        fn new() -> Self {
            let keep = tempfile::tempdir().unwrap();
            let root = keep.path().canonicalize().unwrap();
            let own = owner_of(&root);
            let mut world = Self {
                _keep: keep,
                root,
                own,
                homes: HashMap::new(),
                groups: HashMap::new(),
                callers: HashMap::new(),
            };
            world.homes.insert(own, world.root.join("home/own"));
            fs::create_dir_all(world.home(own)).unwrap();
            world.caller(PLUGIN, PLUGIN_PID, own, &unit_of(own, "clock"));
            world.caller(PERSON, PERSON_PID, own, "0::/user.slice/session-1.scope\n");
            world
        }

        fn caller(&mut self, name: &str, pid: u32, uid: u32, groups: &str) {
            self.callers.insert(name.to_owned(), BusPeer { pid, uid });
            self.groups.insert(pid, groups.to_owned());
        }

        fn system(&self) -> SystemPaths {
            SystemPaths::new(self.root.join("system"))
        }

        fn home(&self, uid: u32) -> PathBuf {
            self.homes[&uid].clone()
        }

        fn user(&self, uid: u32) -> UserPaths {
            UserPaths::of_home(&self.home(uid)).unwrap()
        }

        fn install(&self, uid: u32, id: &str, actions: &[&str]) {
            let user = self.user(uid);
            install_into(
                &user.plugins_dir(),
                &user.plugin_receipts_dir(),
                id,
                &rights(actions),
            );
        }

        fn install_system(&self, id: &str, actions: &[&str]) {
            let system = self.system();
            install_into(
                &system.plugins_dir(),
                &system.plugin_receipts_dir(),
                id,
                &rights(actions),
            );
        }

        fn gated(&self, answer: Answer) -> Gated {
            GatedAuthority::new(
                FakeAuthority::answering(answer),
                FakeCallers(self.callers.clone()),
                SystemAdmission::new(
                    FakeResolver(self.groups.clone()),
                    FakeHomes(self.homes.clone()),
                    self.system(),
                ),
            )
        }

        fn denials(&self, uid: u32) -> Vec<denials::Denial> {
            denials::read_system(&self.system().plugin_denials_dir(), uid)
        }
    }

    fn ask(authority: &Gated, caller: &str) -> Result<Answer, AgentError> {
        zbus::block_on(authority.check(&Question::new(caller, ACTION, false)))
    }

    /// The refusal of the gate: code 3, the plugin and the right named, polkit not asked.
    fn assert_refused(world: &World, caller: &str, plugin: &str) {
        let authority = world.gated(Answer::Allowed);
        let error = ask(&authority, caller).expect_err("the gate refuses");
        assert_eq!(error.id(), "auth.required");
        assert_eq!(error.code(), rachi_agent::ExitCode::AuthRequired);
        assert_eq!(error.details()["plugin"], plugin);
        assert_eq!(error.details()["right"], format!("polkit:{ACTION}"));
        assert!(
            authority.inner.asked().is_empty(),
            "polkit must not be asked"
        );
    }

    /// The subject is alive: the same world lets the caller through to polkit.
    fn assert_passes(world: &World, caller: &str) {
        let authority = world.gated(Answer::Allowed);
        assert_eq!(
            ask(&authority, caller).expect("the gate lets it through"),
            Answer::Allowed
        );
        assert_eq!(authority.inner.asked().len(), 1, "polkit is asked");
    }

    #[test]
    fn gated_authority_denies_undeclared_action_with_code_3() {
        let world = World::new();
        world.install(world.own, "clock", &["org.rachi.other"]);
        assert_refused(&world, PLUGIN, "clock");
        let journal = world.denials(world.own);
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].plugin, "clock");
        assert_eq!(journal[0].right, format!("polkit:{ACTION}"));
        // Nothing was written into the home of the user.
        assert!(!world.user(world.own).plugin_denials_file().exists());
        world.install(world.own, "clock", &[ACTION]);
        assert_passes(&world, PLUGIN);
    }

    #[test]
    fn declared_action_reaches_polkit_and_polkit_still_decides() {
        let world = World::new();
        world.install(world.own, "clock", &[ACTION]);
        let authority = world.gated(Answer::Refused);
        let from_plugin = Question::new(PLUGIN, ACTION, false);
        let from_person = Question::new(PERSON, "org.rachi.other", true);
        for question in [&from_plugin, &from_person] {
            assert_eq!(
                zbus::block_on(authority.check(question)).unwrap(),
                Answer::Refused
            );
        }
        assert_eq!(authority.inner.asked(), [from_plugin, from_person]);
        assert!(world.denials(world.own).is_empty());
    }

    #[test]
    fn a_plugin_installed_nowhere_has_no_rights() {
        let world = World::new();
        assert_refused(&world, PLUGIN, "clock");
        world.install(world.own, "other", &[ACTION]);
        assert_refused(&world, PLUGIN, "clock");
        world.install(world.own, "clock", &[ACTION]);
        assert_passes(&world, PLUGIN);
    }

    #[test]
    fn a_caller_nobody_can_identify_is_refused_with_code_3() {
        let mut world = World::new();
        world.install(world.own, "clock", &[ACTION]);
        // The bus knows the name, the process is gone.
        world.callers.insert(
            ":1.3".into(),
            BusPeer {
                pid: 30,
                uid: world.own,
            },
        );
        for caller in [":1.3", ":1.404"] {
            let authority = world.gated(Answer::Allowed);
            let error = ask(&authority, caller).unwrap_err();
            assert_eq!(error.id(), "auth.required");
            assert_eq!(error.details()["right"], format!("polkit:{ACTION}"));
            assert!(
                authority.inner.asked().is_empty(),
                "polkit must not be asked"
            );
        }
        assert_passes(&world, PLUGIN);
    }

    /// The right is the system's when the system has the plugin; a system plugin that cannot be
    /// trusted is not replaced by what the user laid out under the same id.
    #[test]
    fn the_system_place_goes_first() {
        let world = World::new();
        world.install_system("clock", &[ACTION]);
        assert_passes(&world, PLUGIN);
        world.install(world.own, "clock", &[]);
        assert_passes(&world, PLUGIN);
        world.install_system("clock", &[]);
        world.install(world.own, "clock", &[ACTION]);
        assert_refused(&world, PLUGIN, "clock");
        let manifest = world.system().plugins_dir().join("clock/manifest.json");
        fs::write(&manifest, manifest_text("clock", &rights(&[ACTION]))).unwrap();
        assert_refused(&world, PLUGIN, "clock");
    }

    /// Nothing is remembered between two calls.
    #[test]
    fn a_right_is_known_and_gone_at_the_next_call() {
        let world = World::new();
        let authority = world.gated(Answer::Allowed);
        world.install(world.own, "clock", &[]);
        assert!(ask(&authority, PLUGIN).is_err());
        world.install(world.own, "clock", &[ACTION]);
        assert!(ask(&authority, PLUGIN).is_ok());
        fs::remove_dir_all(world.user(world.own).plugins_dir().join("clock")).unwrap();
        assert!(ask(&authority, PLUGIN).is_err());
        assert_eq!(authority.inner.asked().len(), 1);
    }

    /// Two users with a plugin of the same id: the answer for one never comes from the files of
    /// the other, in either order, from one and the same daemon.
    #[test]
    fn one_user_never_gets_the_rights_of_another() {
        let mut world = World::new();
        let other = STRANGER;
        world.homes.insert(other, world.root.join("home/other"));
        world.caller(":1.9", 90, other, &unit_of(other, "clock"));
        world.install(world.own, "clock", &[ACTION]);
        world.install(other, "clock", &[]);
        if runs_as_root() {
            // Make the other home really the other user's, so that only its content refuses.
            let user = world.user(other);
            for file in [
                user.plugins_dir().join("clock/manifest.json"),
                user.plugin_receipts_dir().join("clock.json"),
            ] {
                assert!(give_to(&file, other));
            }
        }
        let authority = world.gated(Answer::Allowed);
        for _ in 0..3 {
            assert!(ask(&authority, PLUGIN).is_ok());
            let error = ask(&authority, ":1.9").unwrap_err();
            assert_eq!(error.details()["plugin"], "clock");
        }
        assert_eq!(authority.inner.asked().len(), 3);
        assert_eq!(world.denials(other).len(), 3);
        assert!(world.denials(world.own).is_empty());
    }

    /// A process whose uid is not the one of the service manager its unit is under.
    #[test]
    fn a_unit_of_another_user_is_refused() {
        let mut world = World::new();
        world.install(world.own, "clock", &[ACTION]);
        world.install_system("sysclock", &[ACTION]);
        let other = STRANGER;
        // The other user sits in a unit of the first one; so does root (a set-uid helper).
        world.caller(":1.5", 50, other, &unit_of(world.own, "clock"));
        // A plugin unit under no service manager of a user at all.
        world.caller(
            ":1.6",
            60,
            world.own,
            "0::/system.slice/rachi-plugin@clock.service\n",
        );
        // Not even for a plugin of the system.
        world.caller(":1.7", 70, other, &unit_of(world.own, "sysclock"));
        for (caller, plugin) in [(":1.5", "clock"), (":1.6", "clock"), (":1.7", "sysclock")] {
            assert_refused(&world, caller, plugin);
            let authority = world.gated(Answer::Allowed);
            let error = ask(&authority, caller).unwrap_err();
            assert_eq!(error.details()["reason"], "unit_of_another_user");
        }
        assert_passes(&world, PLUGIN);
    }

    #[test]
    fn a_user_without_a_home_has_only_system_plugins() {
        let mut world = World::new();
        let homeless = STRANGER;
        world.caller(":1.5", 50, homeless, &unit_of(homeless, "clock"));
        world.caller(":1.6", 60, homeless, &unit_of(homeless, "sysclock"));
        world.install(world.own, "clock", &[ACTION]);
        world.install_system("sysclock", &[ACTION]);
        assert_refused(&world, ":1.5", "clock");
        assert_passes(&world, ":1.6");
    }

    /// The unit name is the user's to choose: an id that is not a plugin id never becomes a path.
    #[test]
    fn an_id_with_path_parts_is_refused() {
        let mut world = World::new();
        let own = world.own;
        world.install(own, "clock", &[ACTION]);
        // What `..` would reach: a manifest one level above the plugins, vouched by a receipt.
        let user = world.user(own);
        let above = user.plugins_dir().parent().unwrap().to_path_buf();
        fs::write(
            above.join("manifest.json"),
            manifest_text("..", &rights(&[ACTION])),
        )
        .unwrap();
        let receipt =
            Receipt::of_directory("..", "1.0.0", &user.plugins_dir().join("clock"), vec![])
                .unwrap();
        receipt::write(&user.plugin_receipts_dir(), &receipt).unwrap();
        // A hidden directory (the scratch of an install is one) laid out like a plugin.
        world.install(own, ".hidden", &[ACTION]);
        let hostile = [
            "..",
            ".",
            ".hidden",
            "a\\x2fb",
            "clock/../clock",
            "Clock",
            "",
        ];
        for (number, id) in hostile.iter().enumerate() {
            let caller = format!(":2.{number}");
            let groups = format!("0::/user@{own}.service/rachi-plugin@{id}.service\n");
            world.caller(&caller, 100 + number as u32, own, &groups);
        }
        for (number, id) in hostile.iter().enumerate() {
            let caller = format!(":2.{number}");
            match *id {
                // No plugin unit at all in these two: the path splits at `/`, an empty id is none.
                "" | "clock/../clock" => assert_passes(&world, &caller),
                id => assert_refused(&world, &caller, id),
            }
        }
        assert_passes(&world, PLUGIN);
    }

    fn assert_link_refused(link: &Path, target_moved_to: &Path) {
        fs::rename(link, target_moved_to).unwrap();
        symlink(target_moved_to, link).unwrap();
    }

    /// Every directory on the way, replaced by a link to the very same content.
    #[test]
    fn a_symlinked_directory_on_the_way_gives_no_rights() {
        let user_steps: [fn(&UserPaths, &Path) -> PathBuf; 6] = [
            |_, home| home.to_path_buf(),
            |_, home| home.join(".local"),
            |user, _| user.plugins_dir(),
            |user, _| user.plugins_dir().join("clock"),
            |user, _| user.plugin_receipts_dir(),
            |user, _| user.plugin_receipts_dir().parent().unwrap().to_path_buf(),
        ];
        for step in user_steps {
            let world = World::new();
            world.install(world.own, "clock", &[ACTION]);
            assert_passes(&world, PLUGIN);
            let link = step(&world.user(world.own), &world.home(world.own));
            assert_link_refused(&link, &world.root.join("moved"));
            assert!(link.join(".").exists(), "the link leads to the content");
            assert_refused(&world, PLUGIN, "clock");
        }
        // The two files themselves.
        for file in ["manifest", "receipt"] {
            let world = World::new();
            world.install(world.own, "clock", &[ACTION]);
            let user = world.user(world.own);
            let link = match file {
                "manifest" => user.plugins_dir().join("clock/manifest.json"),
                _ => user.plugin_receipts_dir().join("clock.json"),
            };
            assert_link_refused(&link, &world.root.join("moved"));
            assert_refused(&world, PLUGIN, "clock");
        }
    }

    #[test]
    fn a_manifest_that_is_a_fifo_is_refused_without_waiting() {
        let world = World::new();
        world.install(world.own, "clock", &[ACTION]);
        assert_passes(&world, PLUGIN);
        let manifest = world
            .user(world.own)
            .plugins_dir()
            .join("clock/manifest.json");
        fs::remove_file(&manifest).unwrap();
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &manifest,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::from_raw_mode(0o644),
            0,
        )
        .unwrap();
        let (done, waited) = mpsc::channel();
        let authority = world.gated(Answer::Allowed);
        thread::spawn(move || {
            let refused = ask(&authority, PLUGIN).is_err() && authority.inner.asked().is_empty();
            let _ = done.send(refused);
        });
        let refused = waited
            .recv_timeout(Duration::from_secs(5))
            .expect("the daemon does not wait for a FIFO");
        assert!(refused);
    }

    #[test]
    fn huge_files_give_no_rights() {
        use crate::system_admission::FILE_BYTES;
        let padded = |limit: u64, id: &str| {
            let text = manifest_text(id, &rights(&[ACTION]));
            format!("{text}{}", " ".repeat(limit as usize - text.len()))
        };
        // A manifest of exactly the limit is read; one byte more is not.
        let world = World::new();
        world.install(world.own, "clock", &[ACTION]);
        let user = world.user(world.own);
        let manifest = user.plugins_dir().join("clock/manifest.json");
        let rewrite = |text: String| {
            fs::write(&manifest, text).unwrap();
            let directory = user.plugins_dir().join("clock");
            let receipt = Receipt::of_directory("clock", "1.0.0", &directory, vec![]).unwrap();
            receipt::write(&user.plugin_receipts_dir(), &receipt).unwrap();
        };
        rewrite(padded(FILE_BYTES, "clock"));
        assert_passes(&world, PLUGIN);
        rewrite(padded(FILE_BYTES + 1, "clock"));
        assert_refused(&world, PLUGIN, "clock");
        // A receipt past the limit, and a sparse manifest of a terabyte.
        rewrite(manifest_text("clock", &rights(&[ACTION])));
        assert_passes(&world, PLUGIN);
        let receipt = user.plugin_receipts_dir().join("clock.json");
        let text = fs::read_to_string(&receipt).unwrap();
        fs::write(
            &receipt,
            format!("{text}{}", " ".repeat(FILE_BYTES as usize)),
        )
        .unwrap();
        assert_refused(&world, PLUGIN, "clock");
        fs::write(&receipt, text).unwrap();
        assert_passes(&world, PLUGIN);
        fs::File::options()
            .write(true)
            .open(&manifest)
            .unwrap()
            .set_len(1 << 40)
            .unwrap();
        let started = Instant::now();
        assert_refused(&world, PLUGIN, "clock");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// Holds as root too: there the files are given to a stranger, here the user asked about is
    /// one the files do not belong to.
    #[test]
    fn files_of_another_user_give_no_rights() {
        for file in ["manifest", "receipt"] {
            let mut world = World::new();
            world.install(world.own, "clock", &[ACTION]);
            assert_passes(&world, PLUGIN);
            let user = world.user(world.own);
            let path = match file {
                "manifest" => user.plugins_dir().join("clock/manifest.json"),
                _ => user.plugin_receipts_dir().join("clock.json"),
            };
            if give_to(&path, STRANGER) {
                // Root runs the test: the home is root's, one file in it is a stranger's.
                assert_refused(&world, PLUGIN, "clock");
            } else {
                assert!(!runs_as_root(), "root could not give a file away");
                // The home of somebody else, filled by the tester: every file in it is foreign.
                let other = world.own + 1;
                world.homes.insert(other, world.home(world.own));
                world.caller(":1.9", 90, other, &unit_of(other, "clock"));
                assert_refused(&world, ":1.9", "clock");
            }
        }
    }

    /// The manifest was changed after the install and the receipt was not.
    #[test]
    fn a_manifest_the_receipt_does_not_vouch_for_gives_no_rights() {
        let world = World::new();
        // Another action of the same length: the size still fits the receipt, the bytes do not.
        world.install(world.own, "clock", &["org.rachi.test.plugiX"]);
        let user = world.user(world.own);
        let manifest = user.plugins_dir().join("clock/manifest.json");
        fs::write(&manifest, manifest_text("clock", &rights(&[ACTION]))).unwrap();
        assert_refused(&world, PLUGIN, "clock");
        // A receipt of another plugin under this name; a manifest of another id.
        world.install(world.own, "other", &[ACTION]);
        let receipts = user.plugin_receipts_dir();
        fs::copy(receipts.join("other.json"), receipts.join("clock.json")).unwrap();
        fs::copy(user.plugins_dir().join("other/manifest.json"), &manifest).unwrap();
        assert_refused(&world, PLUGIN, "clock");
        fs::remove_file(receipts.join("clock.json")).unwrap();
        assert_refused(&world, PLUGIN, "clock");
        world.install(world.own, "clock", &[ACTION]);
        assert_passes(&world, PLUGIN);
    }

    /// A decision reads the plugin it is about: thousands of others cost it nothing.
    #[test]
    fn very_many_plugins_do_not_slow_a_decision() {
        let world = World::new();
        let user = world.user(world.own);
        for number in 0..3000 {
            let directory = user.plugins_dir().join(format!("filler-{number}"));
            fs::create_dir_all(&directory).unwrap();
            fs::write(directory.join("manifest.json"), "{").unwrap();
        }
        world.install(world.own, "clock", &[ACTION]);
        let authority = world.gated(Answer::Allowed);
        let started = Instant::now();
        for _ in 0..200 {
            assert!(ask(&authority, PLUGIN).is_ok());
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "200 decisions took {:?}",
            started.elapsed()
        );
    }

    /// The race between the look and the open: the manifest flips between a harmless file and a
    /// link to one that declares the right (with a receipt that vouches for the linked bytes).
    /// There is no moment at which the link is followed.
    #[test]
    fn a_manifest_swapped_for_a_link_is_never_followed() {
        let world = World::new();
        world.install(world.own, "clock", &[ACTION]);
        assert_passes(&world, PLUGIN);
        let user = world.user(world.own);
        let directory = user.plugins_dir().join("clock");
        let manifest = directory.join("manifest.json");
        // The receipt now vouches for the bytes with the right; they move out of the place.
        let wanted = world.root.join("wanted.json");
        fs::rename(&manifest, &wanted).unwrap();
        let harmless = directory.join(".harmless");
        let link = directory.join(".link");
        let stop = Arc::new(AtomicBool::new(false));
        let flipping = Arc::clone(&stop);
        let flips = thread::spawn(move || {
            let mut count = 0_u32;
            while !flipping.load(Ordering::Relaxed) {
                fs::write(&harmless, manifest_text("clock", "{}")).unwrap();
                fs::rename(&harmless, &manifest).unwrap();
                symlink(&wanted, &link).unwrap();
                fs::rename(&link, &manifest).unwrap();
                count += 1;
            }
            count
        });
        let authority = world.gated(Answer::Allowed);
        for _ in 0..3000 {
            assert!(ask(&authority, PLUGIN).is_err(), "a link was followed");
        }
        stop.store(true, Ordering::Relaxed);
        assert!(
            flips.join().unwrap() > 10,
            "the manifest did flip meanwhile"
        );
        assert!(authority.inner.asked().is_empty());
    }
}
