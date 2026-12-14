# QML experiments: results

Record of the QML-side experiments. Part 1 of experiment 8 (T3) is below; part 2 (T4) follows it; part 3 (T5) appends here.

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

## Experiment 8, part 2: `Rachi.Core` (cxx-qt) fills the same singletons

Setup: [`apps/rachi-core-qml`](../../apps/rachi-core-qml). Rust has the QObject `ThemeSource` (`Rachi.Core`):
`start(path)` reads `Theme.json`, checks the whole theme against the key list (`theme.rs`), polls the file every
50 ms (`watch.rs`) and emits `loaded(flatJson)` (`{"color.bg.base": ..., ...}`, every key) or `failed(message)`;
`catalog(language)` returns the I18n catalog from a Rust map. The QML host
([`CoreHost.qml`](../../apps/rachi-core-qml/host/CoreHost.qml), 35 lines) only walks the flat keys and writes the
typed `Rachi.Ui` properties, as `FixtureHost.fillByCall` does.

**T3's choice held: typed singleton, filled by function call after a whole-theme key check.** What Rust can and
cannot do:

- Rust cannot reach a QML singleton by itself: a `QObject` made by cxx-qt does not see the `Rachi.Ui` singletons
  (`QQmlEngine::singletonInstance` is not wrapped by cxx-qt-lib 0.10). The way that works without C++ glue is the
  second one named in T4: a cxx-qt QObject that the QML host calls into / listens to. Rust owns the rule (the
  key check, the file, the watch); QML owns the 10-line write loop.
- The key check lives in Rust only for `Rachi.Core`; the QML fixture host keeps its own copy. One home per host
  is acceptable for the experiment; production has one home: `rachi-theme` validates, both hosts write.
- Live change: a rename of a new `Theme.json` over the old one reaches the probe within one poll (test below).
  A theme with a missing key gives `failed("theme key missing: color.fg.primary")` and the previous theme stays.
- The same `Probe.qml` (not a copy) is loaded by both hosts. The static module is invisible to the stock
  `qmltestrunner`, so the Core side runs in `rachi-core-qml tests/core_probe.qml <file>`.

Test `same_component_same_result_on_core_and_fixture` (`apps/rachi-core-qml/tests/same_result.rs`): runs
`qmltestrunner` on `tst_probe_snapshot.qml` (fixture host: dark, light, missing key) and our binary on
`core_probe.qml` (the test rewrites the theme file after every printed `SNAPSHOT` line: dark, light, missing key),
both print one line per step through [`snapshot.js`](snapshot.js); the lists are compared for equality (colour,
width, scheme, translated label, `Surfaces.windowSurfaces`, load result). Green.

Findings:

- The type name `Probe` exists in `Rachi.Core` (T2 prototype) and in `qml/experiments`: import the directory
  `as Experiments` when both are in one file.
- Components of one QML file complete in an order you cannot rely on: set `I18n.catalog` in the host's `start()`,
  not in `Component.onCompleted`, or the first snapshot still shows the id.
- No `notify` crate in the container cache; a std polling thread (`CxxQtThread::queue` back to the Qt thread)
  needs no dependency except `serde_json`. Owner 12 (dynamic plugin or not) is not touched by this part.

## How to run (part 2)

    mise run dev-shell
    cd apps/rachi-core-qml && cargo test        # includes the comparison test
