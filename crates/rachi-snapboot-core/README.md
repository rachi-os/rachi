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

`rachi-snap::btrfs::good` finds the last good snapshot by the files snapper leaves beside each one:
in the initramfs there is no snapper.

## Tests

`tests/initrd.rs` runs a start over a model of the machine, with a power cut before every change;
`tests/bless.rs` covers the confirmation and the watchdog.
