# adopt-apply

Protection before `rachi adopt` changes a machine someone else installed (the first half of the
apply; the steps that change the system follow in the same journal). Pure library over `Host` and
`SnapshotFs`, so every test runs on `FakeHost` and `MemSnapshotFs`.

## What it does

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
