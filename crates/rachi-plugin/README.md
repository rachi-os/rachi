# rachi-plugin

Plugins of the shell (spec 05.3). This crate holds the model of `manifest.json`, its static rules and the host requirement; the
receipt, the install transaction, update, rollback, uninstall and the scaffold of `plugin new` are here; the CLI is `tools/rachi`.

## What is inside

| Module | Holds | State |
|---|---|---|
| `manifest` | `Manifest` and its parts, `Manifest::parse` for the JSON text, `schema()` | written |
| `admission` | `Admission`: the one decision of the privileged side. `admit(pid, &Right)` is `Ok` for a non-plugin peer or a declared right, else `auth.required` (3) with `details.plugin`/`details.right`, journaled. A peer nobody can look up is refused the same way, with `details.right` only and no journal line (there is no plugin to name). Owns the places (`PluginPlace`) and the refresh-on-revision rule (once per second at most) of `ipc_gate`: the gate of a daemon of one user, whose places are fixed at start | written |
| `system_admission` | `SystemAdmission<R, H>`: the decision of a system daemon, which serves every user (ADR-0066). `admit(Caller { pid, uid }, &Right)`: the control group of the pid names the plugin unit and the `user@<uid>.service` above it; a unit that is not under the service manager of the caller's own uid is refused (`details.reason` `unit_of_another_user`). The plugin is looked for by id in the system place, then in the place of that uid: home from `Homes` (`DatabaseHomes` reads `SystemPaths::user_database`, never the environment), standard places from `UserPaths::of_home`. Two files per decision, manifest and receipt, read through `foreign`; the manifest counts when the receipt of the same id names its size and sha256. A system plugin that cannot be trusted is not replaced by a user's of the same id. Nothing is cached: a right is known at the next call, no user is answered from another's files, no memory grows. Refusals go to `SystemDenials` under the caller's uid. See «System daemons» below | written |
| `foreign` | `read_beneath(base, relative, owners, limit)`: a file somebody else may have written. The path is walked name by name over open descriptors with `O_NOFOLLOW` (through `rustix`, no `unsafe`), below the base on one mount only, `O_NONBLOCK`; not `openat2`, which `RestrictSUIDSGID=yes` in a unit turns off; then `fstat` of the open descriptor: regular, owned by one of `owners`, within `limit`; at most `limit + 1` bytes read. `Unread::{Missing, Path, NotRegular, Owner, TooLarge, Io}` | written |
| `polkit_gate` | `GatedAuthority<A: Authority, C: Callers, R, H>`: wraps the polkit `Authority` of `rachi-dbus`. The bus says the caller's pid and uid (`Callers::peer_of`), `SystemAdmission` checks `polkit:<action>` against the manifest of the plugin before polkit is asked; non-plugin callers go straight to polkit; a caller the bus cannot name is refused with `auth.required`. `system_authority(&connection, &paths)` makes the real one (`SystemGatedAuthority`); `rachi-pkg-helper` and `rachi-inputd` use it, and the test `no_service_asks_polkit_around_the_gate` fails when any source outside `rachi-dbus` and this module makes `SystemAuthority` itself | written |
| `ipc_gate` | `PluginIpcGate`: `rachi_ipc::gate::Gate` over `Admission` for a daemon. The daemon gives a `Policy` (the right of a subscription, `fn(topic) -> Right` for a request); a denied peer gets `auth.required` with `details.right` `ipc:wm.window_action`. `user_gate(system, policy)` makes the gate of a user's daemon: plugins of the user and of `system`, the control groups always from the real `/proc` (a test root given to the daemon has none) | written |
| `denials` | the journal of denials: `DenialJournal::record`, `read`; the last 64 in `plugin-denials.json` in the user state directory (`UserPaths::plugin_denials_file`), replaced whole through temp + `rename`; the doctor finding `plugin.permission_denied` reads it. `SystemDenials` is the journal of system daemons: `<uid>.json` in `SystemPaths::plugin_denials_dir`, read and replaced under a lock (two daemons write it), the file root's with mode 0600 plus an access list that lets exactly that uid read; `read_system(dir, uid)` is what the doctor reads | written |
| `validate` | `validate(&Manifest) -> Vec<Finding>`, the static rules of `rachi plugin validate`; ids `plugin.manifest_*` | written |
| `qml` | `validate_qml(dir) -> Vec<Finding>`: the QML half of `rachi plugin validate <dir>`. Every `.qml`, `.js`, `.mjs` file under the directory is read with `rachi_qml_lint::plugin::check_source`, the checker of `rachi-dev qml-lint`; ids `plugin.qml_runtime_boundary`, `plugin.qml_js_loop`, `plugin.qml_js_function_length`, and `plugin.file_not_checked` for what was not read. `read_text(path, limit)`: a regular file as text, never through a symlink, never past the limit. See «QML of a plugin» below | written |
| `permissions` | the allowlist rows (`ipc`, `polkit`) a right must expand to | written |
| `negative_tests` | `TABLE`: every right kind (`ipc`, `polkit`) -> the name of the test of its negative branch (a plugin without the right gets code 3); `kind_of(&Right)` is an exhaustive `match`. `every_permission_kind_has_a_negative_test` fails when a kind of `permissions::ALLOWLIST` or a `Right` variant has no row, or a named `fn` is missing from the workspace sources (ADR-0041 p. 6) | written |
| `receipt` | `Receipt` (`schemaVersion`, id, version, files with `sha256`/mode/size, components), `read` -> `ReceiptState`, atomic `write`; paths come from `rachi-paths` | written |
| `installed` | `check_installed` (files against the receipt), `scan` (which plugin directories may be loaded; the version is the receipt's) | written |
| `install` | `install(source, &Layout)` and `install_with` (a hook before every `Step` for fault injection), `recover`, `classify` (the whitelist), `Journal` | written |
| `install::check_source` | what «our repositories» means (ADR-0038): a source is a direct child of `SystemPaths::plugin_packages_dir`, symlinks and `..` resolved; else `InstallError::SourceForeign` | written |
| `change` | `update`, `rollback`, `uninstall` (and `*_with` fault hooks, `check_*` for `--dry-run`, `update_with_policy`/`Downgrade`, `version_order`), `recover`/`recovery_of`, `Crash` (test seam: a hook returning `Crash::error()` stops the change as a dead process would), `ChangeJournal`; `Changed` | written |
| `system` | `bump(&Layout, marker, transaction)`/`plan`: receipts of the system plugins from their directories, revision raised once per transaction (marker file), for the pacman hook; `Bumped` | written |
| `pending` | `scan(plugins_dir, receipts_dir)`: journals of interrupted changes and hidden `.<id>.*` leftovers (the kept `.previous` pair is not one); ids `plugin.journal_pending`, `plugin.leftover` | written |
| `scaffold` | `files(id)`: the six files of `rachi plugin new`, clean under `validate` | written |
| `errors` | the ids `plugin.path_outside_whitelist` (code 2), `plugin.source_invalid` (2), `plugin.already_installed` (1), `plugin.install_failed` (1), `plugin.install_rollback_failed` (1), `plugin.source_foreign` (2), `plugin.no_previous` (1), `plugin.has_unlisted_files` (1), `plugin.target_not_empty` (2), `plugin.manifest_invalid` (4, the `validate` findings of the source manifest, checked in the plan of install and update), `plugin.qml_invalid` (4, the `validate_qml` findings, checked in the plan and again on the staged copy of install and update), `plugin.recovery_pending` (1), `plugin.downgrade_refused` (2); `ALL` | written |
| `generations` | `Generations`: `start`, `open` (continue the session a one-shot helper left in `state.json` of the loads directory), `advance(revision, &Scan)`, `release`, `current`, `path_of`; the per-generation symlinks of the shell | written |
| `loads` | what the shell host needs: `revision_key(&[PlaceState])` (stable across processes; differs when a counter or the trust in a place does), `qml_entries(&Manifest)` (the QML files of the extension points). Used by `rachi plugin loads` | written |
| `identity` | `PluginIdentity::from_peer(&Resolver, pid)`: pid -> cgroup -> unit `rachi-plugin@<id>.service` -> plugin id; `Resolver` (fake in tests), `ProcResolver` reads `SystemPaths::process_cgroup_file`; `PluginUnit::of_groups` also gives the uid of the `user@<uid>.service` above the unit | written |
| `service` | `unit_of(id)` = `rachi-plugin@<id>.service`; `resolve(&InstalledPlugin)`: the one program of the manifest's `services`, a file under `<plugin>/service/` that the receipt lists, regular, executable, links resolved, else a `Refusal`; the unit template is `distributions/arch/packaging/plugin/` | written |
| `gate` | `Allowlist::from_manifests` (generated from the manifests, never written: `ipc` patterns via `rachi_ipc::topics::matches`, `polkit` actions as declared), `Gate::decide(pid, &Right)` -> `Decision::{NotAPlugin, Allowed, Denied{plugin, right}, Unidentified{right}}`; `Unidentified` is a peer whose control group cannot be read (a child connected and exited): refused with `auth.required`, not served as a non-plugin | written |
| `host` | `TABLE` (extension point -> required `shell.*`), `requirement_of`, `compatibility` -> `Verdict` | written |

## The manifest

The field names are the ones of 05.3, camelCase on the wire. `kinds` stays a list of strings and
`barWidget.priority` stays optional on purpose: an unknown extension point or a widget without a
priority is a finding of `validate`, which needs the text to name it, not a parse failure.
A field nobody knows is refused (`deny_unknown_fields`): a manifest is data shipped by a
package and a misspelled `requires` must not pass unnoticed.

`rachi schema plugin-manifest` prints the JSON Schema.

## The receipt

`<id>.json` in `UserPaths::plugin_receipts_dir()` (`~/.local/state/rachi/plugins`) or
`SystemPaths::plugin_receipts_dir()` (`/var/lib/rachi/plugins`). A corrupt file, a missing field or a
`schemaVersion` newer than this code reads makes the directory unknown (`plugin.receipt_unknown`);
a directory without a receipt is not loaded (`plugin.directory_without_receipt`); a directory whose
files differ from the receipt is not loaded either (`plugin.receipt_hash_mismatch`,
`plugin.receipt_mode_changed`, `plugin.receipt_file_missing`, `plugin.receipt_file_extra`).

## The install

A file transaction in `Layout { plugins_dir, receipts_dir }` (`UserPaths::plugins_dir` and
`plugin_receipts_dir`, or the system ones). Order: plan (every path checked, nothing written), journal
(`.<id>.install-journal.json` next to the receipt), files copied into `.<id>.staging` inside `plugins_dir`,
`rename` to `<id>`, receipt written last, journal removed. A failure at any `Step` rolls back by the
journal: staging, plugin directory, receipt and journal are removed; the two parent directories stay.
`recover` finishes a crashed install (receipt valid: only the journal goes; else rollback).

The destination follows the kind of the content (`classify`): `manifest.json`, QML (`.qml .js .mjs`,
`qmldir`) and resources (`.json .svg .png .jpg .webp .ttf .otf .md .txt`, `LICENSE`, `README`) go to
`<id>/`, everything under `service/` to `<id>/service/`. An absolute path, `..`, any symlink, a file
that is not regular or of an unknown kind, and a manifest entry point or `settingsSchema` that does
so, is refused with `plugin.path_outside_whitelist` (exit code 2) before anything is written. An
id that is not a safe directory name is `plugin.source_invalid`; an id already installed is
`plugin.already_installed`. The install never enables a widget and never starts a service.

## System daemons (ADR-0066)

Every service with polkit actions asks through `polkit_gate::system_authority`. What a root daemon does with the
files of a user, and what it does not:

- the uid and the pid come from the bus, the home from the local user database. A user it does not list
  (systemd-homed, a directory service) has no plugins of their own for a system daemon; neither has a user who
  moved `XDG_DATA_HOME` or `XDG_STATE_HOME`: only the standard places under the home are read;
- no symbolic link is passed at any step, the home's own path included, and no mount is crossed below the home;
- a file is used when it is regular and belongs to that uid or to root (in the system place: to root or to the
  daemon's own uid), up to 1 MiB each. A FIFO does not hold the daemon (`O_NONBLOCK`); a hard link to another
  user's file fails the owner check; a file that grows after the look is cut at the limit;
- nothing is enumerated, so the number of installed plugins does not matter, and nothing is cached;
- root writes nothing into a home. The journal is `/var/lib/rachi/plugin-denials/<uid>.json`, root's own, readable
  by that uid through a POSIX access list (no `chown`: the daemons keep no capability for it, and a file the user
  owned could be rewritten by any program of the user). Where the file system has no access lists the journal
  stays readable by root only.

Not closed, as the ADR says: the manifest and the receipt belong to the user, so another program of that user can
write a right into both. The gate only takes away; polkit is asked after it. Also not closed: the bus names the
process that opened the connection, so a pid that was reused by a program outside any plugin unit is taken for no
plugin; and a home on a file system the user serves (FUSE with `allow_other`) could make a read wait.

## Install and update check the QML (ADR-0066 p. 5)

`plan` runs `validate_qml` on the source (the refusal `--dry-run` gives too), and the transaction runs it again on
the staged copy before anything is promoted, so the bytes checked are the bytes installed. Findings are
`plugin.qml_invalid` (code 4) with the findings in `details.findings`; the transaction is undone, and an install
also removes the directories it had to create. An installed plugin is not disabled by this.

## Only our packages (ADR-0038)

`check_source(source, packages_dir)` is the whole meaning of «only packages from our repositories» in v1.0.
The package manager checks the channel signature and lays each plugin out as a directory of its own in
`SystemPaths::plugin_packages_dir` (`<data>/plugin-packages/<id>`); nothing else writes there, so a source is
ours when, canonicalised, it is a direct child of that directory. A path elsewhere, a symlink out of it, a
nested directory, the directory itself, a missing path: `plugin.source_foreign` (code 2) with `source` and
`allowed`. `rachi plugin install` and `update` call it before they read the source. A catalog or a URL is the
later milestone. The check does not look at ownership of the directory: it relies on the package manager.

## Update, rollback, uninstall

Each is renames plus one receipt write, the revision raised last, every step undone in reverse order when a
later one fails (`Step` hooks inject the faults in `tests/change.rs`). Nothing is deleted before the revision
is raised: what is replaced is moved aside first.

- **update** moves the plugin directory to `.<id>.previous` in `plugins_dir` and its receipt to
  `.<id>.previous.json` in `receipts_dir` (hidden: `directories_of` skips dot names), then puts the new files
  and receipt in place. The previous version stays until the next update replaces it (05.3 does not say where
  a rollback finds it). The same version again changes nothing.
- **rollback** swaps current and previous, so a second rollback goes forward again. No previous copy:
  `plugin.no_previous`.
- **uninstall** removes the directory, the receipt and the kept version, by the receipt: a file the receipt does
  not list makes it refuse (`plugin.has_unlisted_files`), because 05.3 removes only listed files.

**Journal and recovery.** Update, rollback and uninstall write `.<id>.change-journal.json` next to the receipt
before their first step and record every step *before* doing it (a move, or a file created). A pending journal
makes another change of that plugin `plugin.recovery_pending`. `change::recover(layout, id)` settles it, and may
itself be interrupted and run again:

| Where it stopped | Direction | Why |
|---|---|---|
| before the revision was raised (any step: staging, moves, receipt) | undone: recorded steps are taken back last first; a step that never ran is skipped (a move is undone only when its target is there and its origin is not) | nobody has seen the change; `recover` has no source to go forward with |
| after the revision was raised (journal says `raised`) | finished: what was moved aside (`.<id>.dropped`, `.<id>.removing`) is deleted | the new state is complete and visible; going back would raise the revision again for nothing |
| between the raise and the journal noting it | undone; the counter stays one too high, which is harmless | the shell rereads and finds the same set |

An install journal is settled as before (`install::recover`: receipt in place, completed; else removed);
`change::recover` covers both and reports `Recovery::{Nothing, Undone, Finished}`. In-process failures still
undo the same way through the same journal (also after the raise: a fault at `Commit` leaves the old version,
counter raised).

**Downgrade.** `update` refuses a source whose version is older than the installed one by
`version_order` (dotted numbers; a `-pre`/`+build` tail ignored; not numbers: unordered, taken) with
`plugin.downgrade_refused`, unless `Downgrade::Allow` (`--allow-downgrade`). Rollback is not an update and is
not checked.

## System plugins (the pacman hook)

Packages lay system plugins down in `SystemPaths::plugins_dir`; nobody installs them with `rachi plugin`, so
`system::bump` (called by `rachi plugin revision bump --system`, from `distributions/arch/hooks/plugin-revision`)
writes their receipts from the directories (version and kinds from `manifest.json`; a receipt that already equals
the files is not rewritten), removes the receipt of a plugin whose directory is gone, and then raises the system
revision once. Order of several plugins in one transaction does not matter: receipts come from the disk, not from
a list. The receipts are written before the raise, so a crash between them is repaired by running the hook again.
Idempotence: the caller's transaction id is kept in a marker in the volatile directory; the same id again does
nothing, no id always raises. 05.3 open question 3 stays a proposal: the name of the command and this ordering.

## The revision

`revision.json` next to the receipts of each place (`UserPaths::plugin_revision_file`,
`SystemPaths::plugin_revision_file`): `schemaVersion`, the counter `revision`, `writtenAt`. `revision::bump`
reads and raises the counter under the exclusive `flock` of `revision.json.lock` (`std::fs::File::lock`,
no extra crate, no `unsafe`) and writes a temp file in the same directory, then `rename`; so parallel
installs lose no increment and a reader never sees half a file. `revision::read` gives `Absent`,
`Known` or `Unknown` (corrupt, unreadable, or a `schemaVersion` newer than 1): the finding id is
`plugin.place_unknown` and the place loads no plugins. `bump` replaces a corrupt file (the counter
restarts at 1) and refuses a newer one. A successful install raises the revision inside its
transaction (`Step::Revision`, after the receipt, before the journal goes). `PlaceBatch` gathers a
series of placement writes into one revision: `record(at)` per write, `flush_due(file, now)` raises it
once the window (default 500 ms, proposed, 05.3 open question 5) has passed since the last write.

## The generations

The shell caches a component by its path, so a changed plugin must come to it under a new path. `Generations`
(`generations.rs`) keeps symlinks `$XDG_RUNTIME_DIR/rachi/plugin-loads/g<N>/<id>` to the installed plugin
directories (`UserPaths::plugin_loads_dir`; the manager takes the directory as an argument). `start` clears
what a previous session left; `advance(revision, &scan)` makes `g<N+1>` for `scan.loaded` when the revision
differs from the one the current generation was made for (else `None`); the previous current stays, because
the shell still uses it, until `release(N)` removes it. The current generation is never released. Nothing is
written outside the runtime directory, so a logout or reboot leaves nothing. The host calls this in T37.

## Licence

MIT OR Apache-2.0.

## QML of a plugin

`qml::validate_qml(dir)` walks the plugin directory and gives each `.qml`, `.js` and `.mjs` file (extension matched
without case) to `rachi-qml-lint`, the library `rachi-dev qml-lint` uses. Evidence is `<file>:<line>: <message>`,
the file relative to the plugin directory.

| Finding | Means |
|---|---|
| `plugin.qml_runtime_boundary` | `Process`, `XMLHttpRequest`, a string starting with `file:`, `http:` or `https:`, or `Quickshell.Io` |
| `plugin.qml_js_loop` | a loop: `for (`, `while (`, `.forEach(`, `.map(`, `.filter(`, ... |
| `plugin.qml_js_function_length` | a JS function of more than 15 lines |
| `plugin.file_not_checked` | something the walk did not read, so the plugin cannot pass: a symlink of any name (never followed, so nothing outside the directory is read), a file with a checked extension that is not regular (a pipe, a device; never opened), larger than 1 MiB, not UTF-8 or unreadable; an unreadable directory; a directory more than 16 levels deep; more than 4096 entries |

Which rules and why: the runtime boundary (ADR-0018 p. 7; 05.3 and 05.4 name `Quickshell.Io`, `Process`,
`XMLHttpRequest` and `file:`/`http:` loads) applies, and no file name exempts a file: the repository's exception
list and its test exemptions are paths of the repository, and a plugin chooses its own paths. The import list,
the literal rules and the accessibility rules of `rachi-dev qml-lint` are rules of the files of `Rachi.Ui`
(05.2, 17.2, 23.2); the spec does not ask them of a plugin, so they are not applied.

Where it runs: `rachi plugin validate <dir>` only. `install` and `update` check the manifest (`validate`) and the
file whitelist as before and do not read QML; `validate --installed` compares files with the receipt and does not
read QML either.

This is a static check of our own plugins, not a sandbox (ADR-0041 p. 8, ADR-0038): a plugin runs in the shell
process, bounded only by the surface of the host API, and a text rule misses what does not look like its pattern
(the list is in `crates/rachi-qml-lint/README.md`). The file is looked at and then opened, so a file swapped
between the two steps is read as whatever it became, up to the size limit; that is acceptable for a check a
developer and CI run on a source tree, and is one more reason it is not a security boundary.

Tests: `tests/qml.rs` (the walk: symlinks, size, encoding, depth, pipes), fixtures `tests/fixtures/qml/<name>`
(one plugin per violation and a clean one), and through the binary `tools/rachi/tests/plugin_qml.rs`
(`evil_plugin_*`, `repo_plugins_pass_validate`).
