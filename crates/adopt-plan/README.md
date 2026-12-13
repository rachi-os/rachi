# adopt-plan

The plan of `rachi adopt` as data: from the facts of an Arch system someone else installed to
what would be done to it, or to a refusal. The command (T6) shows it as text and as `--json`;
the apply step (T4) walks its steps.

## What is inside

| Part | For |
|---|---|
| `probe(host, paths, wanted)` | reads the facts through `Host`: `os-release`, the root file system and its btrfs subvolumes, dm-crypt under the root, the boot partition and the loader that left a directory in its `EFI`, Secure Boot, the snapper configuration of the root, the display manager, the Wayland sessions, the installed packages. It changes nothing |
| `plan(facts, wanted)` | the pure function: `AdoptPlan::Refused` or `AdoptPlan::Plan` |
| `AdoptFacts` | what the plan looks at; plain data, built by hand in tests |
| `AdoptWanted::arch` | what adopt puts on a machine: the session packages (the installer medium's list without the base system and the display manager), the files it lays, the user configs it sets aside, the services |
| `AdoptPlan`, `AdoptStep` | the answer; serialisable, field names are the `--json` contract |

## Why a crate of its own

`install-plan` is pure and has no host; the probe needs `rachi-host`, and its `plan.rs` is already
over a thousand lines. A plan that cannot partition or encrypt is easiest to keep that way when
the crate has no way to name such a step.

## Refusals

| id | when |
|---|---|
| `adopt.nixos` | `ID=nixos`; the reason points to a module for their configuration |
| `adopt.cachyos_waits` | `ID=cachyos`, until the repository priority question is answered (spec 25.2) |
| `adopt.unsupported_distribution` | anything else that is not `arch`, also Arch derivatives |
| `adopt.already_rachios` | the install record is there, or `ID=rachios` |

## Guarantees

| id | holds when |
|---|---|
| `encryption` | the root is on LUKS (kept as it is); otherwise a warning |
| `root_snapshots` | btrfs with `@`, `@home` and `@snapshots` (spec 02.2); any other layout or file system does not, and the reason says why |
| `package_rollback` | always: from the record |
| `boot_counter` | never on an adopted system: their loader stays |
| `secure_boot_keys` | always: the keys are never replaced |

The snapshot is `SnapperRoot` when snapper has a configuration for the root on btrfs (whatever the
layout), `OurBtrfs` on our subvolume names, `None` otherwise.

## The steps

`TakeSnapshot` (absent when there is no snapshot), `WriteRecord`, `MoveUserConfigs`,
`InstallPackages`, `AddSession`, `LayDefaults`, `EnableServices`, `WriteInstallToml`. The list is
a closed enum with nothing that partitions, formats, encrypts or touches the boot loader.
