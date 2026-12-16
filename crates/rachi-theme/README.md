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
| `qml` | `interface()` is the text of `qml/Rachi/Ui/Theme.qml`, `fill()` of `apps/rachi-shell/Rachi/Shell/Theme/ThemeFill.qml`: both files are generated from the schema. The fill is where the alpha notation turns: Theme.json and `rachi theme show` write `#RRGGBBAA`, QML reads eight digits as `#AARRGGBB`, so `ThemeFill` reorders every colour and the colour of every shadow on the way in |
| `contrast` | WCAG contrast of two theme colours, alpha laid over a backdrop |
| `icons` | the icon set of `Rachi.Ui` (D-003): `load(dir)` reads `design/icons/lucide` (`set.json`, the licence, the SVG files) and refuses a file that is not the one the manifest pins by sha256; `unlisted` names SVG files the manifest does not list; `qml(set)` is the text of `qml/Rachi/Ui/IconSet.qml`. No network |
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
control sizes, the layout group, and every `component.*` but the bar's (`component.barPanel.*`: heights and text
sizes of D-005, the geometry of D-006), the live island's (`component.island.*`, D-007, with its colour roles
`color.island.*`, `effects.opacity.island`, `motion.duration.{island,wave}` and `motion.easing.island`) and the icon
sizes (`component.icon.size.*`, D-003).

## Changing it

1. Add the token to `design/tokens` and a line to `design/tokens/CHANGELOG.md`.
2. Add the key to `schema::keys()`.
3. Regenerate the QML: `cargo test -p rachi-theme --test base -- --ignored write_generated_qml`.
4. Rebuild the theme the gallery and the QML tests draw with (`qml/gallery/fixtures/theme`):
   `cargo test -p rachi-theme --test base -- --ignored write_gallery_theme_fixtures`.

## Changing the icon set

The set holds only the icons the interface uses. To add one: copy its SVG file, unchanged, from the release
`set.json` pins (`source`, `sha256` of the archive) into `design/icons/lucide`, add its name with the sha256 of the
file (and `directional` for an arrow or a chevron) to `set.json`, then
`cargo test -p rachi-theme --test icons -- --ignored write_generated_icon_set`. A new release of the set is a new
`version`, `source` and archive `sha256`, every file copied again with its checksum, and the `LICENSE` of that release.

## Check

    cargo nextest run -p rachi-theme

`tests/base.rs` builds the real `design/tokens`: `theme_json_has_all_contract_keys`, a missing key of every group
and a wrong type or range are load errors naming the key, broken tokens (cycle, unknown reference, unit, type,
range, flat map, alias, contract) are refused with the key, `theme_qml_equals_the_schema`, the contrast of every
text role on its surfaces (4.5:1) and the D-005 bound: text over `bg.base` at `effects.opacity.bar` over white and
over black, in both schemes; the same for the island (`island_text_holds_contrast_closed_and_open_over_white_and_black`),
which is one in both schemes, and its decided sizes; `gallery_theme_fixtures_equal_the_base`. `tests/icons.rs`: the set is pinned and holds
only what is listed, a changed icon or licence is refused with its name, `icon_set_qml_equals_the_set`. The hosts are tested where they live: `tools/rachi/tests/theme.rs`,
`tools/rachi/tests/shell_theme.rs`, `apps/rachi-core-qml`.
