# rachi-plugin

Plugins of the shell (spec 05.3). This crate holds the model of `manifest.json`, its static rules and the host requirement; the
receipt and the install come in later tasks of M9.

## What is inside

| Module | Holds | State |
|---|---|---|
| `manifest` | `Manifest` and its parts, `Manifest::parse` for the JSON text, `schema()` | written |
| `validate` | `validate(&Manifest) -> Vec<Finding>`, the static rules of `rachi plugin validate`; ids `plugin.manifest_*` | written |
| `permissions` | the allowlist rows (`ipc`, `polkit`) a right must expand to | written |
| `host` | `TABLE` (extension point -> required `shell.*`), `requirement_of`, `compatibility` -> `Verdict` | written |

## The manifest

The field names are the ones of 05.3, camelCase on the wire. `kinds` stays a list of strings and
`barWidget.priority` stays optional on purpose: an unknown extension point or a widget without a
priority is a finding of `validate`, which needs the text to name it, not a parse failure.
A field nobody knows is refused (`deny_unknown_fields`): a manifest is data shipped by a
package and a misspelled `requires` must not pass unnoticed.

`rachi schema plugin-manifest` prints the JSON Schema.

## Licence

MIT OR Apache-2.0.
