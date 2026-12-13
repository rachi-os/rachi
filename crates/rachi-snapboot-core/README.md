# rachi-snapboot-core

A start of the system: counted in the initramfs, confirmed in the system, or made from the last
good snapshot. Everything is done through `rachi-host`, so the steps are tested on a model of a
machine. The program that runs it is `tools/rachi-snapboot`, which also describes how a start
goes; `rachi snap` uses it too.

| Module | Holds |
|---|---|
| `counting` | the counter on the boot partition (its rules are in `rachi-boot`, module `counter`): `count`, `confirm`, where the partition is |
| `initrd` | what the kernel command line asks for and the order of the steps |
| `replace` | the last good snapshot and the overlay in place of the root; the flag `/run/rachi/snapboot` (`Flag`: the snapshot and the reason) |
| `watchdog` | the deadline of a start |
| `bless` | the confirmation, what keeps a system from being good, the mark of a good one |
| `last_image` | the kernel and the initramfs of the last good start, for the menu entry "last good system". `renew_on` and `build_usual` take the boot partition's mount as a parameter (an adopted machine has it at `/boot`); without a `/etc/kernel/cmdline` the command line is the one the machine started with, minus `BOOT_IMAGE=` and `initrd=` |

`rachi-snap::btrfs::good` finds the last good snapshot by the files snapper leaves beside each one:
in the initramfs there is no snapper.

## The last good image

A snapshot cannot heal a kernel: the boot loader starts it before there is a snapshot. So the boot
loader has a second entry with files of its own (`BootLayout::last_good`), made again at a good start
whenever the kernel or the initramfs is another than it was made of (`EFI/rachi/last-good` on the boot
partition says which). The image names no snapshot: the initramfs takes the newest good one that has
the modules of its kernel. The configuration of the boot loader is never written here.

On UEFI the image is replaced by one rename. On BIOS there are two files: a cut between them spoils
this entry until the next good start, while the usual entry has just been found good.

## Tests

`tests/initrd.rs` runs a start over a model of the machine, with a power cut before every change;
`tests/last_image.rs` does the same for the last good image; `tests/bless.rs` covers the confirmation and the watchdog.
