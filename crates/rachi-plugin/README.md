# rachi-plugin

Plugins of the shell (spec 05.3). This crate holds the model of `manifest.json`, its static rules and the host requirement; the
receipt and the install transaction are here; the CLI comes in later tasks of M9.

## What is inside

| Module | Holds | State |
|---|---|---|
| `manifest` | `Manifest` and its parts, `Manifest::parse` for the JSON text, `schema()` | written |
| `validate` | `validate(&Manifest) -> Vec<Finding>`, the static rules of `rachi plugin validate`; ids `plugin.manifest_*` | written |
| `permissions` | the allowlist rows (`ipc`, `polkit`) a right must expand to | written |
| `receipt` | `Receipt` (`schemaVersion`, id, version, files with `sha256`/mode/size, components), `read` -> `ReceiptState`, atomic `write`; paths come from `rachi-paths` | written |
| `installed` | `check_installed` (files against the receipt), `scan` (which plugin directories may be loaded; the version is the receipt's) | written |
| `install` | `install(source, &Layout)` and `install_with` (a hook before every `Step` for fault injection), `recover`, `classify` (the whitelist), `Journal` | written |
| `errors` | the ids `plugin.path_outside_whitelist` (code 2), `plugin.source_invalid` (2), `plugin.already_installed` (1), `plugin.install_failed` (1), `plugin.install_rollback_failed` (1); `ALL` | written |
| `generations` | `Generations`: `start`, `advance(revision, &Scan)`, `release`, `current`, `path_of`; the per-generation symlinks of the shell | written |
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
