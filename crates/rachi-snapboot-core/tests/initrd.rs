//! A start in the initramfs, over a model of the machine.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rachi_boot::counter::{Counter, DIRECTORY, TRIES};
use rachi_host::{FakeHost, FakeTree, Output};
use rachi_paths::SystemPaths;
use rachi_snapboot_core::initrd::{self, Asked, AskedRoot, Outcome};
use rachi_snapboot_core::replace::{Flag, Reason};

const ROOT: &str = "/machine";
const RELEASE: &str = "7.3.6-arch1-1";
const USUAL: &str = "root=/dev/mapper/root rootflags=subvol=@ rw";

/// What lies on a partition while it is not mounted.
type Disk = Rc<RefCell<FakeTree>>;

struct Machine {
    host: FakeHost,
    paths: SystemPaths,
    boot: Disk,
}

/// Copies the files of one tree into another, under another directory.
fn copy(from: &FakeTree, old: &Path, to: &mut FakeTree, new: &Path) {
    for path in from.paths() {
        if let (Ok(below), Some(content)) = (path.strip_prefix(old), from.file(path)) {
            to.put_file(new.join(below), content, 0o644);
        }
    }
}

impl Machine {
    /// The partitions are put into the tree by `mount` and taken back by
    /// `umount`, so that nothing is found where nothing is mounted.
    fn new(command_line: &str, counter: &[&str], good: &[u32]) -> Self {
        let paths = SystemPaths::new(ROOT);
        let boot: Disk = Rc::default();
        for name in counter {
            boot.borrow_mut()
                .put_file(Path::new(DIRECTORY).join(name), "", 0o644);
        }
        let mut system = FakeTree::default();
        for number in good {
            let snapshot = PathBuf::from(format!("@snapshots/{number}"));
            system.put_file(
                snapshot.join("info.xml"),
                "<key>rachi-good</key>\n<value>true</value>",
                0o644,
            );
            system.put_file(
                snapshot.join(format!("snapshot/usr/lib/modules/{RELEASE}/modules.dep")),
                "",
                0o644,
            );
        }
        let host = FakeHost::new()
            .with_file(paths.kernel_command_line(), command_line)
            .with_file(paths.kernel_release(), format!("{RELEASE}\n"))
            .with_file(paths.boot_partition_record(), "/dev/disk/by-uuid/B001\n");
        let disk = Rc::clone(&boot);
        host.handle(Box::new(move |tree, argv, _| {
            let words: Vec<&str> = argv.to_vec();
            match words.as_slice() {
                ["udevadm", ..] => {}
                ["mount", "-t", "vfat", _, at] => {
                    copy(&disk.borrow(), Path::new(""), tree, Path::new(at));
                }
                ["mount", "-t", "btrfs", "-o", "ro,subvolid=5", _, at] => {
                    copy(&system, Path::new(""), tree, Path::new(at));
                }
                ["umount", at] => {
                    let at = Path::new(at);
                    if at.ends_with("boot-partition") {
                        let mut left = FakeTree::default();
                        copy(tree, at, &mut left, Path::new(""));
                        *disk.borrow_mut() = left;
                    }
                    tree.remove(at);
                }
                _ => return None,
            }
            Some(Output::default())
        }));
        Self { host, paths, boot }
    }

    fn start(&self) -> rachi_host::Result<Outcome> {
        initrd::run(&mut self.host.clone(), &self.paths)
    }

    fn counter(&self) -> Vec<String> {
        self.boot.borrow().names_in(Path::new(DIRECTORY))
    }

    fn flag(&self) -> Option<Flag> {
        self.host
            .file(self.paths.snapboot_flag())
            .map(|json| serde_json::from_slice(&json).unwrap())
    }
}

#[test]
fn a_usual_start_is_counted_and_changes_no_root() {
    let machine = Machine::new(USUAL, &["current+3"], &[4]);
    assert_eq!(machine.start(), Ok(Outcome::Usual { left: 2 }));
    assert_eq!(machine.counter(), ["current+2"]);
    assert_eq!(machine.flag(), None);
    insta::assert_snapshot!(machine.host.transcript().join("\n"));
}

#[test]
fn the_first_start_makes_the_counter() {
    let machine = Machine::new(USUAL, &[], &[]);
    assert_eq!(machine.start(), Ok(Outcome::Usual { left: TRIES - 1 }));
    assert_eq!(machine.counter(), ["current+2"]);
}

#[test]
fn an_exhausted_system_is_replaced_by_the_last_good_snapshot() {
    let machine = Machine::new(USUAL, &["current+0"], &[4, 11]);
    let flag = Flag {
        snapshot: 11,
        reason: Reason::Bootcount,
    };
    assert_eq!(machine.start(), Ok(Outcome::Replaced(flag)));
    assert_eq!(machine.flag(), Some(flag));
    assert_eq!(machine.counter(), ["current+0"], "nothing is written");
    insta::assert_snapshot!(machine.host.transcript().join("\n"));
    let dropin = machine
        .paths
        .runtime_units_dir()
        .join("sysroot.mount.d/10-rachi-snapshot.conf");
    let dropin = String::from_utf8(machine.host.file(dropin).unwrap()).unwrap();
    insta::assert_snapshot!(dropin);
}

#[test]
fn an_exhausted_system_without_a_good_snapshot_starts_as_it_is() {
    let machine = Machine::new(USUAL, &["current+0"], &[]);
    assert_eq!(machine.start(), Ok(Outcome::NoGoodSnapshot));
    assert_eq!(machine.flag(), None);
}

#[test]
fn a_chosen_snapshot_is_not_counted() {
    let chosen = format!("root=UUID=f00d {} rw", rachi_boot::LAST_GOOD);
    let machine = Machine::new(&chosen, &["current+3"], &[7]);
    let flag = Flag {
        snapshot: 7,
        reason: Reason::Chosen,
    };
    assert_eq!(machine.start(), Ok(Outcome::Replaced(flag)));
    assert_eq!(machine.counter(), ["current+3"]);

    let named = "root=/dev/mapper/root rootflags=subvol=@snapshots/5/snapshot";
    let machine = Machine::new(named, &["current+3"], &[7]);
    assert_eq!(
        machine.start(),
        Ok(Outcome::Replaced(Flag {
            snapshot: 5,
            reason: Reason::Chosen
        }))
    );
}

#[test]
fn the_command_line_is_read_as_the_kernel_reads_it() {
    let parsed = |line: &str| Asked::parse(line).unwrap();
    assert_eq!(
        parsed("root=LABEL=first quiet root=UUID=f00d"),
        Asked {
            device: "/dev/disk/by-uuid/f00d".into(),
            root: AskedRoot::Usual
        }
    );
    assert_eq!(
        parsed("root=/dev/vda2 rootflags=noatime,subvol=/@snapshots/8/snapshot").root,
        AskedRoot::Snapshot(8)
    );
    assert_eq!(Asked::parse("quiet"), None);
}

/// A cut before any change on the boot partition: the next start finds one
/// counter that counts, and it never went up.
#[test]
fn a_power_cut_at_any_step_leaves_a_counter() {
    for before in [vec!["current+3"], vec!["current+1", "current+3"], vec![]] {
        let whole = Machine::new(USUAL, &before, &[]);
        whole.start().unwrap();
        let changes: Vec<String> = whole.host.transcript();
        let first = Counter::read(&before).left.unwrap_or(TRIES);
        for (step, change) in changes.iter().enumerate() {
            let machine = Machine::new(USUAL, &before, &[]);
            machine.host.fail_at(step);
            let _ = machine.start();
            // What was mounted at the cut is what the disk holds.
            let at = machine.paths.runtime_dir().join("boot-partition");
            let tree = machine.host.tree();
            if tree.exists(&at.join(DIRECTORY)) {
                let mut left = FakeTree::default();
                copy(&tree, &at, &mut left, Path::new(""));
                *machine.boot.borrow_mut() = left;
            }
            let after = Counter::read(machine.counter());
            let left = after.left.unwrap_or(TRIES);
            assert!(
                left == first || left + 1 == first,
                "{before:?}, cut at {}: {:?}",
                change,
                machine.counter()
            );
        }
    }
}
