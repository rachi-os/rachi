# rachi-snapboot

Counts the starts of the system and, when it does not come up, starts the last good snapshot in
its place. Units run it, people do not; what it did is in the journal.

| Command | Runs | Does |
|---|---|---|
| `initrd` | in the initramfs, after the disk is open and after the attempt to resume, before the root is mounted | counts the start, chooses the root, starts the watchdog. Always exits with 0: when something fails, the usual root is mounted |
| `disarm` | once people can log in | stops the watchdog |
| `bless` | after `boot-complete.target` | puts the counter back; keeps the system as the last good one when `rachi doctor` has nothing critical. In a system started from a snapshot it does nothing |
| `may-hibernate` | by `systemd-hibernate`, `systemd-hybrid-sleep` and `systemd-suspend-then-hibernate` (`ExecCondition`, `no-hibernation.conf`) | exits with 1, so that the system does not sleep on the disk, while it runs from a snapshot: the memory would come back over another root. The reason goes to the journal |
| `first-image` | by the installer, in the new system | makes the image of the menu entry "last good system" of the kernel on the disk, so that the entry names a file that is there from the beginning |

## How a start goes

1. The counter is an empty file `EFI/rachi/bootcount/current+<left>` on the boot partition, changed
   by one rename (`rachi-boot`, module `counter`). Three tries; every start takes one.
2. With tries left the usual root is mounted. At 0 the newest snapshot with the mark `rachi-good`
   that has the modules of the running kernel is mounted read only, an overlay in memory takes
   the changes, and `/run/rachi/snapboot` says which snapshot it is and why. Without such a
   snapshot the usual root is mounted.
3. `rachi.boot=last-good` on the kernel command line, or `rootflags=subvol=@snapshots/<N>/snapshot`,
   asks for a snapshot without counting.
4. The watchdog gets 180 seconds and nobody feeds it: a start that hangs ends in a reset and has
   been counted. A machine without one, or with one that waits less than 60 seconds, is counted
   too, but a person has to reset it.
5. A confirmed start makes a snapshot with the mark, renews the image of the menu entry "last good
   system" when the kernel or the initramfs is another, and then removes the good snapshots before
   the last two, except those with the mark `rachi-pin`.

The counter cannot mend a broken kernel or initramfs, for this program is in there. A person can: the
entry "last good system" has a kernel of its own.

The steps are in `crates/rachi-snapboot-core`; here are the command line and the words for the
journal. The initramfs hook and the units are in `distributions/arch/packaging/snapboot`. The hook
writes the device of the boot partition into the image (`/usr/share/rachi/boot-partition`), taken
from `/etc/fstab`.

## Tests

On a real system: `scripts/vmtest-boot.sh` runs `crates/rachi-vmtest/tests/boot.rs`.
