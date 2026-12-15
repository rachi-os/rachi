# rachi-theme

The theme contract of RachiOS (spec 05.6): one home for the schema `Theme`, the builder of the base theme and the
whole-theme check. `rachi theme build|show`, `rachi schema theme`, `Rachi.Core` and the shell all use this crate; no
host keeps a key list of its own. No Qt, no paths of the system: the caller says where files are.

| Module | What it holds |
|---|---|
| `schema` | `keys()`: every key `Rachi.Ui` reads, its `Kind` (type and range) and the token it is built from; `Kind::check`; `json_schema()` of `Theme.json` |
| `tokens` | `TokenSet`: W3C Design Tokens as `design/tokens` holds them (nested groups, `$value`, inherited `$type`, `{references}`); a flat map, an unknown reference and a reference cycle are errors |
| `build` | `build(dir)`: both schemes of the base from a token directory, units turned into numbers (`8px` to `8`, `120ms` to `120`); reads `contract.json` and checks `aliases.json`; writes nothing |
| `check` | `check`, `parse`, `flatten`: a theme holds every key with a value of its type, or it is refused with the key (rule 1 and 2); `flatten` gives the theme by property path, what a host writes into the singleton |
| `qml` | `interface()` is the text of `qml/Rachi/Ui/Theme.qml`, `fill()` of `apps/rachi-shell/Rachi/Shell/Theme/ThemeFill.qml`: both files are generated from the schema |
| `contrast` | WCAG contrast of two theme colours, alpha laid over a backdrop |
| `error` | `ThemeError`; every variant names the key (`key()`) |

## The schema

`schema::keys()` is the contract: a key is added there, with the token it comes from, and nowhere else. The token
groups are renamed on the way (`role.*` is `color.*`, `font.*` is `type.*`, `elevation`, `blur` and `opacity` go
under `effects.*`); colour primitives are not keys, a component reads a role. `ui.scheme` is the scheme built;
`ui.effects` and `ui.motion` are state, the base holds `full` and `normal` and the host overwrites them
(`rachi theme show` does). A font family is the first name of the token's list.

A key whose name starts with a digit (`effects.elevation.0`) cannot be a QML property, so the interface reads the
group as one `var` property (`Theme.effects.elevation["2"]`); `leaf_of` is that rule, used by `flatten` and `qml`.

Not in the schema, because no name or value is decided: `space.2xl`, `space.3xl`, `space.4xl` (not QML
identifiers), density, `type.style.*`, `effects.tiers`, the glyph font family, letter spacing, border widths,
control and icon sizes, the layout group, and every `component.*` but the bar's heights and text sizes (D-005).

## Changing it

1. Add the token to `design/tokens` and a line to `design/tokens/CHANGELOG.md`.
2. Add the key to `schema::keys()`.
3. Regenerate the QML: `cargo test -p rachi-theme --test base -- --ignored write_generated_qml`.

## Check

    cargo nextest run -p rachi-theme

`tests/base.rs` builds the real `design/tokens`: `theme_json_has_all_contract_keys`, a missing key of every group
and a wrong type or range are load errors naming the key, broken tokens (cycle, unknown reference, unit, type,
range, flat map, alias, contract) are refused with the key, `theme_qml_equals_the_schema`, the contrast of every
text role on its surfaces (4.5:1) and the D-005 bound: text over `bg.base` at `effects.opacity.bar` over white and
over black, in both schemes. The hosts are tested where they live: `tools/rachi/tests/theme.rs`,
`tools/rachi/tests/shell_theme.rs`, `apps/rachi-core-qml`.
