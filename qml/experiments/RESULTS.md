# QML experiments: results

Record of the QML-side experiments. Part 1 of experiment 8 (T3) is below; parts 2 and 3 (T4, T5) append here.

## Experiment 8, part 1: how a host fills the interface singletons (fixture host)

Setup: `qml/Rachi/Ui` declares `Theme`, `I18n`, `Surfaces` (import only `QtQuick`). `Theme` is a tree of typed
objects (inline components, one per group; a few keys of each of the seven groups plus `ui.*`). The fixture host
([`FixtureHost.qml`](FixtureHost.qml)) reads a `Theme.json`-shaped file ([`fixtures/`](fixtures/)) and fills the
singletons; [`Probe.qml`](Probe.qml) reads them three items deep. The tests are in
[`tst_theme_fill.qml`](tst_theme_fill.qml). Qt 6.12.1, `qmltestrunner`, offscreen.

«Property map» in pure QML: `QQmlPropertyMap` is C++ only (it is what `Rachi.Core` could use in T4). In QML it was
tried as one `property var tokens` holding the whole parsed object, read as `source.tokens.color.fg.primary`.

| | function call (host writes each typed property) | property map (one `var` holding the object) | `Binding` per key |
|---|---|---|---|
| Change reaches nested items live | yes | yes | yes |
| Missing key | load error: the host checks the key list first and throws before any write; unchecked, assigning `undefined` to a `color` property also throws | silent: the leaf reads `undefined`; a missing group is a `TypeError` only at the reading site | not an error: a runtime warning (`Could not find any constructor for value type QQuickColorValueType`), the old value stays |
| Whole theme changes atomically | yes (validate, then write) | yes (one assignment) | no (one binding per key re-evaluates separately) |
| `qmllint` knows the key names | yes (typed groups) | no (`var`) | yes |
| Cost in the host | one key list shared by check and write (19 keys here) | one assignment | one `Binding` per key; `value` is evaluated even when `when` is false, so a null-safe accessor is needed or every start prints warnings |

## Recommendation

Typed singleton, filled by **function call**: the host validates the whole folded theme against the key list,
then writes the typed properties. Reasons: it is the only one where a missing key is a load error before the
singleton changes (05.6 rule 1: the host keeps the previous theme on error), the key names stay visible to
`qmllint`, and all three hosts can do it (Quickshell and fixture in QML; `Rachi.Core` through a QML function or
property writes, T4 to confirm). The property map is the fallback when T4 shows that Rust can only hand over one
object; it then needs the key check in the host and loses `qmllint` on key names.

## Other findings

- `TestCase` functions must start with `test_`; the plan names `fixture_fills_theme_live` and
  `missing_theme_key_is_load_error` are therefore `test_fixture_fills_theme_live` and
  `test_missing_theme_key_is_load_error`.
- Reading a local file from QML (`XMLHttpRequest` on `file:`) needs `QML_XHR_ALLOW_FILE_READ=1`; T6 must set it.
- `property QtObject group: QtObject {...}` loses the member types for `qmllint` (every `Theme.color.bg` is a
  warning). Inline components (`component ColorGroup: QtObject {...}`) keep them: use them in `Theme.qml`.
- `qmllint` prints `Type Theme not declared as singleton in qmldir but using pragma Singleton` when the singleton
  file itself is linted, although `qmldir` declares it (same with and without version); files that use the
  singleton lint clean. T7 should ignore this one message for the three interface files.
- `I18n.t` reads `catalog` inside the function, so a binding that calls it re-evaluates when `catalog` changes
  (tested); the body is 5 lines, inside the 15-line limit of the fallback.
- Names: the specification groups (`type`, `component`, `color.bg.base`) differ from `design/tokens`
  (`font.*`, `role.bg.base`), and `space.2xl`, `space.3xl`, `space.4xl` and `elevation.0` are not valid QML
  identifiers. The mapping `design/tokens` to `Theme.json` keys has to rename them (for D2 and T21).
- `Surfaces`: placeholder only, `overlay(anchor, content)` returns `null` and `windowSurfaces` is `false`; the
  real signature comes with T5.

## How to run

    QML_XHR_ALLOW_FILE_READ=1 QT_QPA_PLATFORM=offscreen /usr/lib/qt6/bin/qmltestrunner -import qml -input qml/experiments
