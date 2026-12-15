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

## Experiment 8, part 3: Quickshell (container, Quickshell 0.3.2, Qt 6.12.1)

Both ways work; **option (a) is chosen** for the shell, (b) stays as the documented fallback.

### How Quickshell was run

No headless Wayland compositor is in the image (`cage`, `weston`, `sway`, `labwc`, `niri`, `Xvfb` are all absent;
no package was installed). Quickshell runs on `QT_QPA_PLATFORM=offscreen` and the experiment configs open no
window, so no compositor is needed for objects, sockets and singletons. What this does **not** cover: anything
that needs `Quickshell.Wayland` (layer shell, `PanelWindow`, `PopupWindow`); that waits for a compositor
(package `cage` or `weston` in the image, or the VM) in M9 T36. Container needs: `XDG_RUNTIME_DIR` pointing to
a writable `0700` directory (otherwise Quickshell crashes at start) and `QS_DISABLE_CRASH_HANDLER=1` (otherwise
the crash reporter keeps the process, and a pipe, alive after a crash). A config directory must be
self-contained: Quickshell replaces any relative-path import that leaves the config folder (`import "../"`) with
an empty `qrc:/qs-blackhole` and fails to load. `shell/Probe.qml` and `shell/snapshot.js` are therefore symlinks
to the shared files. Imports by module name (`Rachi.Ui`, `Rachi.Core`) work from `QML_IMPORT_PATH`. Quickshell
prints that the package was built against Qt 6.12.0 while the system has 6.12.1; nothing crashed, but it
confirms ADR-0018 p. 9 (rebuild Quickshell with every Qt update).

### (a) `Rachi.Core` as a dynamic plugin: works, no CMake needed

[`shell/core-import.sh`](shell/core-import.sh) builds the crate and lets Quickshell load
[`shell/core-import.qml`](shell/core-import.qml): `import Rachi.Core`, `Probe.value = 41`, `bump(1)`, the signal
arrives with 42. Also `qmltestrunner` (stock Qt) imports the same plugin and a `TestCase` passes; the static
module was invisible to it (T4). So dynamic also fixes «the static module is invisible to stock tools».

What cxx-qt 0.10 needs, from reading `cxx-qt-build` 0.10 and trying it:

- `QmlModule::new("Rachi.Core").plugin_type(PluginType::Dynamic)` and `crate-type = ["cdylib"]`. Done here by the
  cargo feature `dynamic-plugin` of `apps/rachi-core-qml` (`build.rs`); the default build stays static.
- The rustdoc says the final binary «should be built with CXX-Qt-CMake» because cxx-qt writes no file layout
  for pure cargo builds. That is only layout: three files are copied by hand (the script does it):
  `<import path>/Rachi/Core/qmldir` and `plugin.qmltypes` from `target/cxxqt/qml_modules/Rachi/Core/`, and the
  `.so` renamed to `libRachi_Core.so` (the name in the generated `optional plugin Rachi_Core` line).
- **One real problem:** the `cdylib` does not export `qt_plugin_instance` and `qt_plugin_query_metadata_v2`:
  the linker drops them from the generated archive, and rustc's version script hides everything it does not
  know. Fix in `build.rs` (two lines): `-Wl,--undefined=<symbol>` for both symbols plus a second version script
  (`plugin-exports.map`) that makes them global. After that `nm -D` lists both and Qt loads the plugin.
- Only one dynamic plugin per library: if more QML modules of Rust code come (`Rachi.Auth`), they are either in
  the same crate/library or each is its own `cdylib`.
- Debug build of the plugin is 68 MB; release is not measured here.

**Owner 12 (where `Rachi.Core` is built for Quickshell)** — recommendation: the same crate built twice (no
second crate), `--features dynamic-plugin` gives the `cdylib`; package it as `rachi-qml-core` into
`/usr/lib/qt6/qml/Rachi/Core/`. Reason: a second crate would have to recompile the same `#[cxx_qt::bridge]` files
and register the same QML types again, and the models, `theme.rs` and `watch.rs` would have to move to a third
crate; with one crate and a feature there is one source and no duplicate. The cost is the 3-file layout step
and the two linker lines above, both owned by one packaging script. The apps keep the static plugin (no
runtime path). Still open for the owner: confirm, or ask for a separate crate.

### (b) The fallback adapter: works, same snapshots

- Rust: [`src/serve.rs`](../../apps/rachi-core-qml/src/serve.rs) and the binary `rachi-core-serve <socket>
  <Theme.json>` (no Qt). One JSON request per line: `{"get":"catalog","lang":"en"}`, `{"get":"theme"}`,
  `{"watch":"theme"}` (answers now and after every change of the file); one JSON reply per line:
  `{"catalog":{...}}`, `{"theme":{flat}}` or `{"error":"..."}`. It reuses `theme.rs` (whole-theme key check) and
  `watch.rs`.
- QML: [`shell/ShellHost.qml`](shell/ShellHost.qml), 50 lines: a `Quickshell.Io.Socket` with a `SplitParser`,
  asks for the catalog and starts the watch when connected, fills `I18n.catalog` and the typed `Theme`
  properties by the same walk as `CoreHost.fill`. It reads **no file**: Rust reads and checks `Theme.json`.
- Test `same_component_same_result_on_shell_adapter_and_fixture`
  (`apps/rachi-core-qml/tests/shell_socket.rs`): starts the server, runs Quickshell on
  [`shell/shell.qml`](shell/shell.qml) (same `Probe.qml`, same `snapshot.js`), rewrites the theme file after
  each snapshot (dark, light, missing key) and compares the three lines with the fixture host. Green;
  the shared helpers moved to `tests/common/mod.rs`, `same_component_same_result_on_core_and_fixture` still passes.
- The fallback `I18n.t` is the one in the interface singleton (`qml/Rachi/Ui/I18n.qml`), the same for all
  hosts: 7 lines, inside the 15-line limit; the adapter has no translation code of its own. Placeholders there
  are fluent-shaped (`{ $name }`), see the spec fixes.
- Not tested: plural forms (fallback cannot, as 23.2 says), `Quickshell.Wayland`, a restart of the server
  (the adapter does not reconnect; `Socket.connected` would need a retry timer).

### Option chosen

**(a)** for `rachi-shell`: it keeps one Rust code path for I18n (fluent, plurals, 23.2 open 2 goes away), one
validator of `Theme.json`, and the tools (`qmltestrunner`, `qmllint`) can import it. **(b)** costs one more
process, a protocol and no plurals, but is small (Rust 110 lines, QML 50 lines) and was proven equal on the
probe, so it stays as the fallback if a Qt update breaks the plugin ABI for one release (ADR-0018 p. 9: the
plugin is rebuilt with Qt and Quickshell, same as Quickshell itself).

### `Surfaces` signature proposal (05.2 open question 2)

Not testable here (no compositor); proposed from `Quickshell.PopupWindow` / `PanelWindow` and the in-window
overlay of T34. The singleton stays in `Rachi.Ui` and imports only `QtQuick`:

    pragma Singleton
    QtObject {
        property bool windowSurfaces            // set by the host: true under Quickshell
        property Item overlayRoot               // set by the root window: the top-level item overlays live in
        function overlay(anchor: Item, content: Component, options: var): Item   // in-window; returns the overlay item
        function close(overlay: Item)
        signal dismissed(Item overlay)          // click outside, Escape
        function surface(kind: string, anchor: Item, content: Component): var  // null unless windowSurfaces
    }

`surface` returns `{ item, bounds: rect, anchorRect: rect }` where `bounds` is the surface in screen
coordinates and `anchorRect` is the anchor mapped into the surface's own coordinates, so a component can flip a
popover without knowing the host. `kind` is a small closed set (`popup`, `panel`, `osd`, `notification`).
Components call `overlay` first; only when `windowSurfaces` is true and the content would leave the window
do they call `surface`. The adapter implements `surface` with `PopupWindow` (anchor taken from `anchor`); the app
host leaves it `null`. This keeps the contract «no component creates a `Window`». To be confirmed with a
compositor (M9 T36) before T34 fixes it.

### Spec fixes (request to the main session; specs not edited here)

1. **05.2 open question 1 and ADR-0018 open question 1:** close with «confirmed: Quickshell 0.3.2 imports
   `Rachi.Core` built as a dynamic QML plugin from cxx-qt 0.10 (`PluginType::Dynamic`, `cdylib`, `QML_IMPORT_PATH`);
   the apps keep the static plugin». ADR-0018 p. 4: say the shell uses `Rachi.Core`, and the fallback is
   kept as a socket adapter. Add the packaging facts (three files, the two exported symbols) to a note under
   05.2 or 06 (package `rachi-qml-core`).
2. **05.2 open question 2:** replace by the result of experiment 8: the host fills the typed singletons by a
   function call after a whole-theme check (part 1), identical in the three hosts; the `Surfaces` signature above
   (to confirm with a compositor).
3. **05.2 open question 4 (`file:` load in the shell adapter):** closed by design: the adapter reads no file;
   Rust serves the checked theme over the socket. The `qml-lint` exceptions list is then the fixture host only,
   plus the permitted `Quickshell.Io.Socket` in the adapter. The key-walk in `fill` is a loop over data
   (ADR-0018 p. 7 forbids those in JS): either list the host adapters as an exception or give the host typed
   setters generated from `Theme.json`'s key list (T21).
4. **05.2 open question 3 and 23.2 open question 3 (name `I18n.t`):** the question text names the same
   `I18n.t` on both sides (probably a rename already done); the code and tests use `t`. Close it.
5. **23.2 open question 2 (plurals on the fallback path):** with (a) chosen the shell has fluent, so the question
   applies only to the fallback. Close it as «the fallback does not support plurals; `rachi i18n check`
   rejects selector messages for shell ids», and drop the 23.2 sentence that the mechanism is invented later.
   If plurals are ever needed on the fallback, the socket can answer `{"get":"text","id":...,"args":...}` with the
   string formatted by fluent in Rust, no JS rules (not built).
6. **23.2 «Запасной путь» format:** the JSON catalog writes placeholders as `{name}`; the working `I18n.t`
   (T3) and both hosts use the fluent form `{ $name }` and one regex. Pick one for `rachi i18n build`; the
   cheapest is to keep `{ $name }` so the same string works in `Rachi.Core`, the fixture and the fallback.
7. **17.2 / `qml-lint`:** the shell test config needs `QS_DISABLE_CRASH_HANDLER=1` and a writable
   `XDG_RUNTIME_DIR`; a config folder must not import files outside itself (symlinks inside it work).

### Left

- Owner 12 confirmation (recommendation above).
- `Quickshell.Wayland` surfaces: needs `cage` or `weston` in the dev image (not installed) or the VM; then
  confirm the `Surfaces` proposal.
- A release-size and startup measurement of the plugin; reconnect in the adapter.
- `qml/Rachi/Ui` unchanged: `Surfaces` stays the placeholder until T34.

## How to run (part 3)

    scripts/dev-shell.sh qml/experiments/shell/core-import.sh      # (a) from the repository root
    cd apps/rachi-core-qml && cargo test                          # (b), inside the container

## Experiment 10: `LayoutMirroring` under layouts, text and images (17.2 open question 1; Qt 6.12.1, offscreen)

Test: `qml/experiments/tst_mirroring.qml` (`test_mirroring_flips_anchors_not_x`,
`test_layouts_text_image_under_mirroring`). A scene with `LayoutMirroring.enabled` and `childrenInherit` is
compared with the same scene without them.

| What | Observed under mirroring |
|---|---|
| `anchors.left: parent.left` | the item sits at the right edge (`x = width - itemWidth`) |
| `x: 10` | unchanged; mirroring does not touch `x` (as 17.2 says) |
| `RowLayout` | the children are laid out right to left (first child right of the last); the property `layoutDirection` stays `Qt.LeftToRight`, so reading it says nothing about the real order |
| `Text` with the default alignment | `horizontalAlignment` stays `AlignLeft`; the effective alignment follows the text itself: Latin stays left, Arabic is right, with or without mirroring |
| `Text` with an explicit `horizontalAlignment: Text.AlignLeft` | `effectiveHorizontalAlignment` becomes `AlignRight` (explicit left/right are mirrored like anchors) |
| `Image.mirror` | not changed: stays `false` (and an explicit `true` stays `true`); `LayoutMirroring` does not flip pictures, a direction icon has to bind `mirror: LayoutMirroring.enabled` itself |

Not observed: the pixels of an image. `grabImage` returns a white image on the offscreen platform (a plain red
`Rectangle` came back white too), so the drawn side of `Image.mirror` is left to the gallery snapshots.

Note for the spec (17.2 open question 1, 23.3): layouts and explicit text alignment mirror by themselves, so
the same rule as for anchors holds (`left`/`right` are start and end). Text with the default alignment is
decided by its own script, not by the layout. Pictures that show a direction are not mirrored for free:
23.3 «иконки направления зеркалятся» needs `mirror: LayoutMirroring.enabled` in the component.

Lint decision: no new rule. Layouts and explicit alignment are consistent with the anchors rule already
written (`horizontal-x`, `direction-compare` cover what breaks it). A rule for `Image.mirror` would have to know
which pictures are directional, which a source scan cannot; it is a component test (the icon in each state
under `Rtl`) and a gallery snapshot instead.

### Language to direction (`Rachi.Ui.Rtl`, T12)

23.2 does not give the rule; it is fixed in `Rtl.qml`: the primary subtag of the language tag is one of
`ar ckb dv fa he ps sd ug ur yi`, so `ar-XB` is right to left and `en-XA` is not. `Rtl` is an `Item` for the
root of a window; `mirrored` follows the language and may be assigned (the matrix does it).

## M9 T54: what the shell uses for `I18n` (2026-12-16)

Experiment 8 was not run again: parts 1 to 3 above stand (decided 2026-12-14). What changed is which of its ways
the packaged shell takes. `rachi-shell` fills `Theme` (M9 T53) and now `I18n` by the same third way, which the
experiment did not have: the host adapter runs a command of `rachi` (`rachi i18n show --json`) with
`Quickshell.Io.Process`, watches the files the answer names and writes the answer into the singleton
([`I18nHost.qml`](../../apps/rachi-shell/Rachi/Shell/I18n/I18nHost.qml)). No plugin to rebuild with Qt, no
second process that stays, and the root workspace still builds without Qt.

- The dynamic plugin `Rachi.Core` (part 3 (a)) is not packaged and the shell does not import it. It stays the
  way for the apps; `apps/rachi-core-qml` now reads its catalog through `crates/rachi-i18n` as well.
- The socket adapter (part 3 (b)) stays an experiment (`shell/ShellHost.qml`).
- Plural forms, which 3 (b) could not do: the Rust side lifts the one selector of a message to the top and ships
  the plural table of the language, so `I18n.t` picks a variant with no rule of a language in JS
  ([rachi-i18n](../../crates/rachi-i18n/README.md)). `I18n.t` is two functions, 13 and 7 lines.
- Tests: `tools/rachi/tests/shell_i18n.rs` (Quickshell 0.3.2 offscreen, the real `rachi i18n show`),
  `qml/tests/tst_i18n.qml`, `qml/gallery/tst_gallery.qml`.
