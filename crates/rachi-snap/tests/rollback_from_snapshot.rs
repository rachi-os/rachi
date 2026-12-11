//! The rollback of a system that runs from the snapshot itself: the root it
//! replaces is the one that did not come up.

use std::path::Path;

use rachi_boot::BootScheme;
use rachi_snap::btrfs::model::Machine;
use rachi_snap::{ConfigId, Meta, RollbackOutcome, Settled, SnapKind, SnapshotFs, SnapshotId};

const CONFIGURATION: &str = "/etc/configuration";
const IN_MEMORY: &str = "/etc/in-memory";
const OPEN_TRANSACTION: &str = "/var/lib/rachi/tx/current.json";

/// A good state is kept, the root is broken after it, and the machine runs
/// from the snapshot of the good state.
fn fallen_back(scheme: BootScheme, broken: impl Fn(&Machine)) -> (Machine, SnapshotId) {
    let machine = Machine::installed_on(scheme);
    machine.write(Path::new(CONFIGURATION), b"good");
    let id = machine
        .btrfs()
        .create(&ConfigId::root(), SnapKind::Single, &Meta::new())
        .unwrap();
    machine.write(Path::new(CONFIGURATION), b"broken");
    broken(&machine);
    machine.reboot_into(2).unwrap();
    assert_eq!(id.to_string(), "root/2");
    machine.write(Path::new(IN_MEMORY), b"written in the snapshot");
    (machine, id)
}

fn both(test: impl Fn(BootScheme)) {
    test(BootScheme::Uefi);
    test(BootScheme::Bios);
}

#[test]
fn the_snapshot_becomes_the_root_and_the_broken_one_is_kept() {
    both(|scheme| {
        let (machine, id) = fallen_back(scheme, |machine| {
            machine.write(Path::new(OPEN_TRANSACTION), b"{}");
        });
        let replaced = machine.identity("@");
        assert_eq!(
            machine.btrfs().rollback(&id).unwrap(),
            RollbackOutcome::NeedsReboot
        );
        assert_eq!(machine.mounts(), Vec::<std::path::PathBuf>::new());
        machine.reboot().unwrap();
        assert_eq!(
            machine.read(Path::new(CONFIGURATION)).as_deref(),
            Some(&b"good"[..])
        );
        assert_eq!(machine.read(Path::new(IN_MEMORY)), None);
        assert_eq!(machine.read(Path::new(OPEN_TRANSACTION)), None);
        let record = machine.btrfs().last_rollback().unwrap().unwrap();
        assert_eq!(record.snapshot, id);
        assert_eq!(machine.identity(&record.backup), replaced);
        assert_eq!(machine.btrfs().settle().unwrap(), Settled::Nothing);
    });
}

#[test]
fn another_snapshot_than_the_one_that_runs_is_refused() {
    let (machine, _) = fallen_back(BootScheme::Uefi, |_| {});
    let before = machine.host().tree();
    let other = "root/1".parse().unwrap();
    let error = machine.btrfs().rollback(&other).unwrap_err();
    assert_eq!(error.id(), "rollback.refused");
    assert_eq!(machine.host().tree(), before);
}

/// After an update the boot partition holds a kernel the snapshot knows
/// nothing of, and the machine was started by the entry with the old one. A
/// cut between the exchange and the switch of the boot loader starts the
/// snapshot's copy with the new kernel: its modules are brought from the
/// root that is replaced, for the running system has none.
#[test]
fn the_modules_of_the_broken_roots_kernel_come_from_that_root() {
    both(|scheme| {
        let fallen_back = || {
            let machine = Machine::installed_on(scheme);
            machine.update_kernel("7.3.8-arch1-1");
            assert!(machine.reboot_into(1).is_err());
            machine.reboot_into_with_its_kernel(1).unwrap();
            assert_eq!(machine.running_kernel(), "7.3.7-arch1-1");
            machine
        };
        let id: SnapshotId = "root/1".parse().unwrap();
        let whole = fallen_back();
        let first = whole.host().transcript().len();
        whole.btrfs().rollback(&id).unwrap();
        whole.reboot().unwrap();
        assert_eq!(whole.running_kernel(), "7.3.7-arch1-1");
        let transcript = whole.host().transcript();
        let copied = transcript
            .iter()
            .position(|line| line.contains("cp -a") && line.contains("/@/usr/lib/modules/7.3.8"))
            .expect("the modules come from the replaced root");
        assert!(copied > first);

        for (step, call) in transcript.iter().enumerate().skip(first) {
            let machine = fallen_back();
            machine.host().fail_at(step);
            let _ = machine.btrfs().rollback(&id);
            machine
                .reboot()
                .unwrap_or_else(|why| panic!("{scheme:?}, cut at `{call}`: {why}"));
        }
    });
}

/// A root without its kernel preset can still be left.
#[test]
fn a_root_that_lost_its_files_is_replaced_all_the_same() {
    both(|scheme| {
        let (machine, id) = fallen_back(scheme, |machine| {
            machine.remove(Path::new("/etc/mkinitcpio.d/linux.preset"));
        });
        machine.btrfs().rollback(&id).unwrap();
        machine.reboot().unwrap();
        assert_eq!(
            machine.read(Path::new(CONFIGURATION)).as_deref(),
            Some(&b"good"[..])
        );
    });
}

/// Cut before every change: the machine still starts from the snapshot or
/// from the root, and the good state is reached by asking once more.
#[test]
fn a_power_cut_at_any_step_can_be_gone_on_from() {
    both(|scheme| {
        let (whole, id) = fallen_back(scheme, |_| {});
        let first = whole.host().transcript().len();
        whole.btrfs().rollback(&id).unwrap();
        let steps = whole.host().transcript().len();
        assert!(steps - first > 10);
        for step in first..steps {
            let (machine, id) = fallen_back(scheme, |_| {});
            machine.host().fail_at(step);
            let _ = machine.btrfs().rollback(&id);
            let cut = &whole.host().transcript()[step];
            machine
                .reboot_into(2)
                .unwrap_or_else(|why| panic!("{scheme:?}, cut at `{cut}`: {why}"));
            match machine.btrfs().rollback(&id) {
                Ok(_) => {}
                Err(error) => {
                    assert_eq!(error.id(), "rollback.refused", "cut at `{cut}`: {error:?}")
                }
            }
            machine
                .reboot()
                .unwrap_or_else(|why| panic!("{scheme:?}, cut at `{cut}`: {why}"));
            assert_eq!(
                machine.read(Path::new(CONFIGURATION)).as_deref(),
                Some(&b"good"[..]),
                "{scheme:?}, cut at `{cut}`"
            );
        }
    });
}
