# adopt-plan

The plan of `rachi adopt` as data: from the facts of an Arch system someone else installed to
what would be done to it, or to a refusal. The command (T6) shows it as text and as `--json`;
the apply step (T4) walks its steps.

## What is inside

| Part | For |
|---|---|
| `probe(host, paths, wanted)` | reads the facts through `Host`: `os-release`, the root file system and its btrfs subvolumes, dm-crypt under the root, the firmware (UEFI when `/sys/firmware/efi` is there), the boot partition (mount, device, file system, size and free bytes from `findmnt`) and the loader that left a directory in its `EFI`, Secure Boot, the snapper configuration of the root, the display manager, the Wayland sessions, the installed packages. It changes nothing |
| `plan(facts, wanted)` | the pure function: `AdoptPlan::Refused` or `AdoptPlan::Plan` |
| `AdoptFacts` | what the plan looks at; plain data, built by hand in tests |
| `AdoptWanted::arch` | what adopt puts on a machine: the session packages (the installer medium's list without the base system and the display manager; it names `rachi-mod-wm-niri` beside `niri`, so an adopted machine gets the bridge and the session configuration, and `rachi-mod-shell-rachi`, the shell module), the files it lays, the user configs it sets aside, the services, the modules (`shell.rachi`) and the session user units; the last two are the installer's own lists (`install_model::SHELL_MODULE`, `SESSION_USER_UNITS`) |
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
| `boot_counter` | when the boot loader decision is `takeover`; otherwise off, and the reason of the decision is in the row |
| `secure_boot_keys` | always: the keys are never replaced |

The snapshot is `SnapperRoot` when snapper has a configuration for the root on btrfs (whatever the
layout), `OurBtrfs` on our subvolume names, `None` otherwise.

## The boot loader decision

`decide(boot, secure_boot)` is pure and gives `BootDecision::Takeover` or `KeepTheirs { reason }`
(`plan.bootloader` in `--json`). Checked in this order, the first that fails keeps theirs:

| Rule | Source |
|---|---|
| started through UEFI; BIOS keeps theirs: Limine there needs a BIOS boot partition or a boot sector and adopt never repartitions | `install-model` layout of BIOS installs |
| Secure Boot off (keys are never replaced) | spec 02.6 |
| their loader is not Limine already (ours would overwrite it) | adopt decision |
| a mounted boot partition with an `EFI` directory, a mount of its own | probe |
| file system `vfat` | ESP is FAT |
| size at least `install_model::ESP_MINIMUM` (1 GiB) | the installer's own minimum, reused |
| free at least `FREE_BYTES_NEEDED` (512 MiB): the UKI, the last good UKI and the copy kept during a rollback (ADR-0050), 3 x 150 MiB, and Limine | estimate of this crate, not an installer number |

An unknown loader does not stop a takeover: ours is added beside theirs and nothing of theirs is
edited. `AdoptWanted::bootloader_takeover` is `true` for Arch: the apply of the takeover exists
(`adopt-apply`, T11b) and the plan adds the tools it runs. A build whose wish has it `false` keeps theirs
and says that it does not take the loader over yet.

On `takeover` the packages of `distributions/arch/adopt/takeover-packages.txt` (`limine`,
`systemd-ukify`, `efibootmgr`) that the machine lacks join `packages_to_add`, so `InstallPackages` puts them
on before the takeover steps; with `keep_theirs` none of them is added. The same list goes into the
offline repository of `scripts/adopt-fixtures.sh`.

## The steps

`TakeSnapshot` (absent when there is no snapshot), `WriteRecord`, `MoveUserConfigs`,
`InstallPackages`, `AddSession`, `LayDefaults`, `EnableServices`, `EnableModules`, `EnableUserUnits`, then, only on `takeover`,
`KeepTheirLoaderEntry`, `InstallLimine`, `BuildUki`, `EnableBootCounter`, `WriteLastGoodEntry`,
`PutOursFirst` (ours is first in the boot order only after everything of it is in place), and
`WriteInstallToml` last. The list is a closed enum with nothing that partitions, formats or encrypts.
