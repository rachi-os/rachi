# adopt-apply

The apply of `rachi adopt` on a machine someone else installed: first the protection, then the steps
that change the system, all in one journal. Pure library over `Host` and `SnapshotFs`, so every test
runs on `FakeHost` and `MemSnapshotFs`.

## What it does

`apply(host, snapshots, paths, plan, clock, options)` runs `protect` and then the other steps of the plan in
its order (below). `protect` alone is still public.

`protect(host, snapshots, paths, plan, clock)` walks the protection steps of an `AdoptPlan` in the
plan's order: `write_record`, `take_snapshot`, `move_user_configs`. The first step of another kind
ends the walk. Before each step a `started` line goes into the journal, after it `done` or
`failed`. Nothing of the user's is ever deleted.

## The record

`/var/lib/rachi/adopt/<stamp>/` (`SystemPaths::adopt_records_dir`), `<stamp>` is `20261210T043229Z`.
A second run gets its own directory; the same stamp twice is an error and the first stays.

| File | Content |
|---|---|
| `plan.json` | the plan as it was shown (written first) |
| `packages-before.txt` | `[explicit]` and `[installed]` sections of `name version` lines |
| `files/<abs path>` | copy of every file the plan replaces, with its mode |
| `files/index.json` | per file: `path`, `existed` (false is the marker "did not exist"), `ownership` (mode, uid, gid) |
| `snapshots.json` | `method` (`snapper_root`, `our_btrfs`, `none`) and `taken`: `{config, id}` with `id` as `<config>/<key>` |
| `journal.jsonl` | one JSON line per event, see below |

Every file is written with `write_atomic` (temporary file, flush, rename, flush of the directory);
the journal is rewritten whole the same way, so a power cut leaves it as it was or with the line.

## The journal

`{"index":2,"step":"move_user_configs","state":"progress","at":"2026-12-10T04:32:29Z","detail":{...}}`

`index` is the position in `plan.steps`; `state` is `started`, `progress` (one change inside the
step, written before it is made, with what undo needs in `detail`), `done` or `failed`. A step whose
last line is `started` or `progress` was cut off (`unfinished`). The apply appends its steps with
`Record::log` under the same rule.

## Snapshots

- `SnapperRoot`: `snapper --config root create --type pre --print-number --description "rachi adopt <time>"`,
  and the same for `home` when `/etc/snapper/configs/home` exists.
- `OurBtrfs`: `SnapshotFs::create(Single)` for `root` and `home` where the file system has them,
  with the mark `rachi-adopt=<stamp>`.
- `None`: nothing is called; `snapshots.json` says `none`.

## User configs

For every local user with a home (uid 1000..60000) and every path of the step that exists below
it: `~/.local/share/rachi/adopt-<stamp>/<relative path>`. Missing parents are made and given to
the user. A rename; across file systems `cp --archive` then `rm`. A `progress` line with
`moved_aside {user, from, to, uid, gid}` is written before each move.

## The apply

Each step is journaled `started`, then `progress` lines (one per change, written before it, with what
undo needs), then `done` or `failed`. A failed step stops the run: later steps do not run, the record
stays, the error is `ApplyError::Step { step, record, cause }`.

| Step | What it does | What it records for undo |
|---|---|---|
| `install_packages` | `pacman --sync --needed --noconfirm [--hookdir <administrator's hooks>/] --hookdir <record>/pacman-hooks/ [--config <conf>] [--overwrite <file>...] <packages>` for the packages not in `packages-before.txt`; the administrator's directory only when it exists (pacman refuses a missing one); the record's directory turns off `90-mkinitcpio-install.hook` (a link to the null device), so a power cut cannot leave half-written initramfs images: `rachi` lays a file under `usr/lib/initcpio` that an adopted machine does not use; `--overwrite` names the plan's `files_to_replace`, which `write_record` has copied already | `progress {"added_packages": [...]}` before pacman: undo removes these and the dependencies they brought |
| `add_session` | checks that `usr/share/wayland-sessions/niri.desktop` (what the `niri` package installs) is there; if so it lays nothing and records nothing. Otherwise it lays our own `rachi.desktop` (`Exec=niri-session`) | the own file only: `progress {"laid_file": {path, existed: false}}` and an `existed: false` entry in `files/index.json` |
| `lay_defaults` | spec 08: for every user (uid 1000..60000) with a home, `~/.config/rachi/defaults` links to `/usr/share/rachi/defaults` (made with `ln`, given to the user). A path that is already there is the user's and stays. System files of the plan that the packages laid and that were not there before are noted. Checks first that every copy the record promises is there | `progress {"defaults_link": {user, link, target, uid, gid}}` per link; `laid_file` per new system file (also `existed: false` in the index) |
| `enable_services` | `systemctl enable <unit>` for the units that `systemctl is-enabled` says are not | `progress {"enabled_service": unit}` per unit: undo disables these |
| `enable_modules` | `rachi module enable <module>` for the modules that `rachi module list --json` (one call, read before the first change) does not show as enabled | `progress {"enabled_module": module}` per module: undo turns these off |
| `enable_user_units` | `systemctl --global enable <unit>` for the units that `systemctl --global is-enabled` says are not (the session user units, for every user) | `progress {"enabled_user_unit": unit}` per unit: undo disables these |
| `write_install_toml` | `/etc/rachi/install.toml` with `schema = 1` and `mode = "adopted"`; a file that is already there is copied into the record first (`Record::keep_extra`) | `progress {"written_file": {path, existed}}` |
| `keep_their_loader_entry` | reads the firmware's boot menu (`efibootmgr`) and writes the order and the entries to `boot-order.json` in the record; nothing of theirs is edited | nothing to undo; the file is what undo restores from |
| `install_limine` | refuses when `limine.conf` or our loader file is already on the boot partition; copies the package's `BOOTX64.EFI` to `EFI/rachi/limine/`, writes `limine.conf` at the root of the boot partition (the usual entry and the last good entry), creates a firmware entry `RachiOS` with `efibootmgr --create-only` (not in the boot order). The boot partition is the mount in the step (`/boot` as often as `/efi`); disk and partition come from `findmnt` and `lsblk` | `written_file {existed: false, made_directories}` per file; `boot_entry {label}` before the entry is created |
| `build_uki` | the usual unified image `EFI/Linux/rachios.efi` of the running kernel through `rachi_snapboot_core::last_image::build_usual` (`ukify`; a side file, then one rename); the command line is `/etc/kernel/cmdline`, else the one the machine started with minus `BOOT_IMAGE=` and `initrd=`. Refuses a name that is taken | `written_file` for the image and its side file |
| `enable_boot_counter` | `EFI/rachi/bootcount/current+3` through `counting::confirm`, and `systemctl enable` for `rachi-boot-check`, `rachi-boot-bless`, `rachi-boot-disarm` | `written_file` for the counter; `enabled_service` per unit |
| `write_last_good_entry` | `rachi_snapboot_core::last_image::renew_on` for the running kernel: `EFI/Linux/rachios-last-good.efi` and its record `EFI/rachi/last-good` | `written_file` for the image, its side file and the record |
| `put_ours_first` | last of the takeover: our entry first in `BootOrder`, the others after it in their order; the only change of the order | `boot_order_changed {before}` before `efibootmgr --bootorder` |


`ApplyOptions::repository` (`rachi adopt --repository <dir>`) adds `--config` with a `pacman-repository.conf` kept in
the record: `Include = /etc/pacman.conf` and a `[rachi-adopt]` section with `Server = file://<dir>` and
`SigLevel = Optional TrustAll`. It is for offline use and tests (the VM tests install from the local repository
image) and is never added without the option: it turns signature checks off for that repository.

## A run that did not finish

`apply` refuses with `ApplyError::Interrupted { record }` when the latest record has neither a done
`write_install_toml` nor a done step named `undo`: the machine still carries half of that run, and a new run
would take it for the original. Resuming is not attempted (every step would have to be repeatable); the way
out is `rachi adopt --undo`, which ends by journaling a step `undo` as `done` on that record.

## Undo

`undo(host, snapshots, paths, record, clock, &UndoOptions)` takes a run back and journals itself in the same
record: a step `undo` (index: after the plan's steps, the same on a second run) with `started`, one `progress`
line `{"reversing": <the line of the change>}` before each reversal, then `done` (the report) or `failed`
(the error). The `done` line is what lets `apply` run again. It works from any journal point: a `progress` line is
written before its change, so each reversal first looks at what is there and does nothing when the change was
never made. Running it again after a cut finishes the job.

**From the record** (the default), changes newest first:

| `progress` detail | Reversal |
|---|---|
| `enabled_service` | `systemctl disable` when `is-enabled` says it is on |
| `enabled_module` | `rachi module disable` when `rachi module list --json` shows it enabled |
| `enabled_user_unit` | `systemctl --global disable` when `systemctl --global is-enabled` says it is on |
| `defaults_link` | the link is removed while `readlink` still gives our target; another target stays (reported in `left`); the directories made for it (`made_directories`) are removed while empty, innermost first |
| `laid_file` / `written_file {existed: false}` | the file is removed when present; for `written_file`, the directories made for it (`made_directories`) are removed while empty |
| `written_file {existed: true}` | restored from `files/` (bytes, mode, `chown`) |
| `added_packages` | one `pacman --remove --nosave --noconfirm`, with the same two hook directories (the mask is laid again when it is gone), with the ones still installed and the packages installed as dependencies that `packages-before.txt` does not list (what came in with them); when `install_packages` never got to `done` (a cut, a failure) every package that list does not have, explicit or not, since an interrupted pacman leaves dependencies marked explicit; then also the lock of the package database, when it is there and no `pacman` runs (a cut leaves it behind); a refusal is `ApplyError::PackagesInUse` naming them, the undo is `failed` and the record intact |
| `boot_order_changed` | `efibootmgr --bootorder` with the order of `boot-order.json` when the firmware has another now |
| `boot_entry` | `efibootmgr --delete-bootnum` for every entry labelled `RachiOS` that `boot-order.json` does not list (an entry of theirs with that label is not ours) |
| `moved_aside` | `to` moved back to `from` when `from` is free; if `from` exists again both stay (reported in `left`); `to` missing means nothing to do |

After the walk every file of `files/index.json` is settled: a copy that differs from the file (bytes, mode, owner) is
written back with its mode and owner, a file that did not exist is removed. This is what puts back a file the
packages overwrote. Empty directories that the run made (`~/.config/rachi`, the `adopt-<stamp>` folder of the
set-aside configs) are left; they hold nothing.

**From the snapshot** (`UndoOptions::from_snapshot`): only when `snapshots.json` says `our_btrfs` and has a `root`
snapshot, `SnapshotFs::rollback` (the call of `rachi snap` and `rachi tx rollback`) makes it the root of the next
start; the running root is not touched and `reboot_required` is true when the layer says so. The caller holds the
lock of the system. A `snapper_root` snapshot or none is `ApplyError::SnapshotUndoUnavailable`: snapper's rollback
depends on the administrator's layout of subvolumes, so the record way is the one there.

`verify(host, record)` is the acceptance check: `pacman --query` (all and `--explicit`) against
`packages-before.txt` by name and version, and every file of the index against its copy (content, mode, owner) or,
for a file that did not exist, its absence. It lists `Difference {what, subject, expected, found}`; a part the run
never reached (no package list, no index) is skipped. The CLI runs it after every undo from the record.
