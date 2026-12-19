#![allow(dead_code)]

mod firmware;
mod model;

#[allow(unused_imports)]
pub use firmware::{Firmware, KERNEL_COMMAND_LINE, esp, their_loader, their_menu};
#[allow(unused_imports)]
pub use model::{Arch, HOOK_MODE, HOOK_OWNER};

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adopt_apply::{JournalEntry, Record, StepState};
use adopt_plan::{AdoptPlan, AdoptStep, BootDecision, SnapshotKind};
use rachi_host::{FakeHost, FileLock, Host, HostError, Output, Result, Watch};
use rachi_paths::SystemPaths;
use rachi_snap::Timestamp;

pub fn replaced_present() -> String {
    SystemPaths::default()
        .package_guard_hook()
        .to_string_lossy()
        .into_owned()
}

pub fn replaced_absent() -> String {
    SystemPaths::default()
        .modules_config()
        .to_string_lossy()
        .into_owned()
}

pub fn first_moment() -> Timestamp {
    Timestamp::from_civil(2026, 12, 10, 4, 32, 29).unwrap()
}

pub fn second_moment() -> Timestamp {
    Timestamp::from_civil(2026, 12, 11, 9, 0, 0).unwrap()
}

pub fn plan_with(snapshot: SnapshotKind) -> AdoptPlan {
    AdoptPlan::Plan {
        packages_to_add: vec!["niri".to_owned()],
        files_to_replace: vec![replaced_present(), replaced_absent()],
        user_configs_to_move: vec![".config/niri".to_owned(), ".config/quickshell".to_owned()],
        modules_to_enable: Vec::new(),
        user_units_to_enable: Vec::new(),
        snapshot,
        bootloader: BootDecision::KeepTheirs {
            reason: "a test".to_owned(),
        },
        guarantees: Vec::new(),
        steps: vec![
            AdoptStep::WriteRecord,
            AdoptStep::TakeSnapshot { kind: snapshot },
            AdoptStep::MoveUserConfigs {
                paths: vec![".config/niri".to_owned(), ".config/quickshell".to_owned()],
            },
            AdoptStep::InstallPackages {
                packages: vec!["niri".to_owned()],
            },
        ],
    }
}

pub const SERVICE: &str = "rachi-pkg-helper.service";
pub const ENABLED_SERVICE: &str = "fstrim.timer";

/// The plan of a whole adopt: protection, packages, session, defaults,
/// services and the install record.
pub fn full_plan_with(snapshot_kind: SnapshotKind) -> AdoptPlan {
    let AdoptPlan::Plan {
        files_to_replace,
        user_configs_to_move,
        snapshot,
        guarantees,
        ..
    } = plan_with(snapshot_kind)
    else {
        unreachable!()
    };
    let packages = vec!["niri".to_owned(), "rachi".to_owned(), "swaybg".to_owned()];
    let steps = vec![
        AdoptStep::TakeSnapshot { kind: snapshot },
        AdoptStep::WriteRecord,
        AdoptStep::MoveUserConfigs {
            paths: user_configs_to_move.clone(),
        },
        AdoptStep::InstallPackages {
            packages: packages.clone(),
        },
        AdoptStep::AddSession,
        AdoptStep::LayDefaults {
            files: files_to_replace.clone(),
        },
        AdoptStep::EnableServices {
            units: vec![SERVICE.to_owned(), ENABLED_SERVICE.to_owned()],
        },
        AdoptStep::WriteInstallToml,
    ];
    AdoptPlan::Plan {
        packages_to_add: vec!["rachi".to_owned(), "swaybg".to_owned()],
        files_to_replace,
        user_configs_to_move,
        modules_to_enable: Vec::new(),
        user_units_to_enable: Vec::new(),
        snapshot,
        bootloader: BootDecision::KeepTheirs {
            reason: "a test".to_owned(),
        },
        guarantees,
        steps,
    }
}

/// The plan of a whole adopt with the takeover of the boot loader: the
/// boot partition is mounted at `/boot`.
pub fn takeover_plan() -> AdoptPlan {
    let AdoptPlan::Plan {
        packages_to_add,
        files_to_replace,
        user_configs_to_move,
        snapshot,
        guarantees,
        mut steps,
        ..
    } = full_plan()
    else {
        unreachable!()
    };
    let last = steps.pop().expect("the install record is the last step");
    steps.extend([
        AdoptStep::KeepTheirLoaderEntry {
            loader: adopt_plan::Bootloader::Grub,
        },
        AdoptStep::InstallLimine {
            esp_mount: esp().to_string_lossy().into_owned(),
        },
        AdoptStep::BuildUki,
        AdoptStep::EnableBootCounter,
        AdoptStep::WriteLastGoodEntry,
        AdoptStep::PutOursFirst,
        last,
    ]);
    AdoptPlan::Plan {
        packages_to_add,
        files_to_replace,
        user_configs_to_move,
        modules_to_enable: Vec::new(),
        user_units_to_enable: Vec::new(),
        snapshot,
        bootloader: BootDecision::Takeover,
        guarantees,
        steps,
    }
}

pub fn full_plan() -> AdoptPlan {
    full_plan_with(SnapshotKind::SnapperRoot)
}

const PASSWD: &str = "root:x:0:0::/root:/bin/bash\n\
daemon:x:5:5::/nonexistent:/usr/bin/nologin\n\
alice:x:1000:1000::/home/alice:/bin/bash\n\
bob:x:1001:1001::/home/bob:/bin/bash\n";

/// A machine with pacman, one user with a niri config, one user without a
/// home, and a `stat` that knows the owner of alice's files.
pub fn machine() -> FakeHost {
    let host = FakeHost::new()
        .with_file(SystemPaths::default().user_database(), PASSWD)
        .with_file(replaced_present(), "old hook\n")
        .with_file("/home/alice/.config/niri/config.kdl", "alice's niri\n")
        .with_file("/home/alice/.config/other/keep", "untouched\n")
        .with_reply(
            "pacman --query",
            Output::ok("glibc 2.42-1\nbase 3-1\nniri 25.8-1\n"),
        )
        .with_reply(
            "pacman --query --explicit",
            Output::ok("base 3-1\nniri 25.8-1\n"),
        )
        .with_reply("snapper --config root create", Output::ok("17\n"))
        .with_reply("snapper --config home create", Output::ok("18\n"));
    let owners: Rc<RefCell<BTreeMap<String, (u32, u32)>>> = Rc::default();
    owners
        .borrow_mut()
        .insert("/home/alice/.config/niri".to_owned(), (1000, 100));
    host.handle(Box::new(move |tree, argv, _| {
        if argv.first() != Some(&"stat") {
            return None;
        }
        let path = argv.last()?;
        if !tree.exists(Path::new(path)) {
            return Some(Output::failed(1, "no such file"));
        }
        let mode = tree.mode(Path::new(path)).unwrap_or(0o755);
        let (uid, gid) = owners.borrow().get(*path).copied().unwrap_or((1000, 1000));
        Some(Output::ok(format!("{mode:o} {uid} {gid}\n")))
    }));
    host
}

pub fn states(entries: &[JournalEntry]) -> Vec<(usize, StepState)> {
    entries
        .iter()
        .map(|entry| (entry.index, entry.state))
        .collect()
}

pub fn journal_of(host: &mut impl Host, record: &Record) -> Vec<JournalEntry> {
    record.journal(host).unwrap()
}

/// A machine that loses power: after `budget` changing calls every call that
/// changes anything fails. Reads keep working, so a test can look at what
/// the disk holds.
pub struct PowerCut {
    inner: FakeHost,
    budget: usize,
}

impl PowerCut {
    pub fn after(inner: FakeHost, budget: usize) -> Self {
        Self { inner, budget }
    }

    fn change(&mut self, what: &str) -> Result<()> {
        if self.budget == 0 {
            return Err(HostError::new(what, "power cut"));
        }
        self.budget -= 1;
        Ok(())
    }
}

impl Host for PowerCut {
    fn run(&mut self, argv: &[&str], stdin: Option<&[u8]>) -> Result<Output> {
        self.change("run")?;
        self.inner.run(argv, stdin)
    }
    fn query(&mut self, argv: &[&str]) -> Result<Output> {
        self.inner.query(argv)
    }
    fn follow(&mut self, argv: &[&str], watch: &mut dyn Watch) -> Result<Output> {
        self.change("follow")?;
        self.inner.follow(argv, watch)
    }
    fn read(&mut self, path: &Path) -> Result<Option<Vec<u8>>> {
        self.inner.read(path)
    }
    fn exists(&mut self, path: &Path) -> Result<bool> {
        self.inner.exists(path)
    }
    fn list(&mut self, path: &Path) -> Result<Option<Vec<String>>> {
        self.inner.list(path)
    }
    fn lock(&mut self, path: &Path) -> Result<Option<FileLock>> {
        self.inner.lock(path)
    }
    fn write_atomic(&mut self, path: &Path, content: &[u8], mode: u32) -> Result<()> {
        self.change("write")?;
        self.inner.write_atomic(path, content, mode)
    }
    fn create_dir(&mut self, path: &Path) -> Result<()> {
        self.change("mkdir")?;
        self.inner.create_dir(path)
    }
    fn remove(&mut self, path: &Path) -> Result<()> {
        self.change("remove")?;
        self.inner.remove(path)
    }
    fn rename(&mut self, from: &Path, to: &Path) -> Result<()> {
        self.change("rename")?;
        self.inner.rename(from, to)
    }
    fn exchange(&mut self, first: &Path, second: &Path) -> Result<()> {
        self.change("exchange")?;
        self.inner.exchange(first, second)
    }
    fn sync(&mut self, path: &Path) -> Result<()> {
        self.change("sync")?;
        self.inner.sync(path)
    }
    fn effective_uid(&self) -> u32 {
        self.inner.effective_uid()
    }
    fn boot_id(&mut self) -> Result<String> {
        self.inner.boot_id()
    }
}

pub fn record_dir(stamp: &str) -> PathBuf {
    SystemPaths::default().adopt_records_dir().join(stamp)
}
