# rachi-plugin

Plugins of the shell (spec 05.3). This crate holds the model of `manifest.json`, its static rules and the host requirement; the
receipt (T8) is here; the install and the CLI come in later tasks of M9.

## What is inside

| Module | Holds | State |
|---|---|---|
| `manifest` | `Manifest` and its parts, `Manifest::parse` for the JSON text, `schema()` | written |
| `validate` | `validate(&Manifest) -> Vec<Finding>`, the static rules of `rachi plugin validate`; ids `plugin.manifest_*` | written |
| `permissions` | the allowlist rows (`ipc`, `polkit`) a right must expand to | written |
| `receipt` | `Receipt` (`schemaVersion`, id, version, files with `sha256`/mode/size, components), `read` -> `ReceiptState`, atomic `write`; paths come from `rachi-paths` | written |
| `installed` | `check_installed` (files against the receipt), `scan` (which plugin directories may be loaded; the version is the receipt's) | written |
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

## Licence

MIT OR Apache-2.0.
