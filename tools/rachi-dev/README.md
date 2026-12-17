# rachi-dev

Developer tooling of the monorepo: the checks that keep its structure honest.

## Commands

| Command | Does |
|---|---|
| `rachi-dev deps` | checks the dependency rule: libraries in `crates/` never depend on binaries in `tools/`, a binary never on a binary; nothing at all on `rachi-niri-bridge`, the repository's only GPL code (ADR-0062); `niri-ipc` only in that bridge |
| `rachi-dev lint [--root <dir>]` | the isolation lint: literal system paths only in the platform crates |
| `rachi-dev qml-lint [--root <dir>]` | QML under `qml/`: the import rules of `Rachi.Ui` (only `QtQuick`, `QtQuick.Controls.Basic`, `QtQuick.Layouts`, `QtQuick.Effects`; the singletons `Theme`, `I18n`, `Surfaces`, `IconSet` only `QtQuick`; never `Rachi.*` or `Quickshell*`), the runtime-boundary and literal rules (below), the accessibility rules (below), then `qmllint` with every warning an error; a clean tree prints `0 findings in <n> files` |
| `rachi-dev affected [--base <rev>] [--files …]` | which packages and tests a change touches, for running only those |
| `rachi-dev schema <errors\|deps\|lint\|affected>` | the JSON Schema of a command's output, or the error table |

Every command takes `--json` and follows the agent contract of `rachi-agent`.

## qml-lint and Qt

The rules read in Rust are the library `crates/rachi-qml-lint` (shared with `rachi plugin validate`) and need no Qt;
this tool walks the tree, calls it and wraps `qmllint`. `qmllint` is found through `qmake6 -query QT_INSTALL_BINS`;
without it that half is skipped with a report (`qmllint: skipped`, exit 0), and `REQUIRE_QT=1` (CI) turns the skip
into a finding (exit 4). `qmllint` runs with `-I qml` over every `.qml` file except `qml/experiments/shell/`
(it needs a built plugin and Quickshell). The one message that is not an error is Qt 6.12's «not declared as
singleton in qmldir but using pragma Singleton», only for the four singleton files. Test fixtures, one tree per
violation, are in `tests/qml_lint_fixtures/`; the import rules are tested without Qt, the `qmllint` tests run
where `qmake6` exists. The QML tests themselves run with `mise run qmltest` (`scripts/qmltest.sh`).

## qml-lint rules (read in Rust from a small tokenizer, no Qt)

The code of this section is `crates/rachi-qml-lint`; what a plugin is checked with is in its README.

Runtime boundary (ADR-0018 p. 7), every `.qml` file under `qml/` except the exception list:

- `runtime-boundary`: the identifier `Process` or `XMLHttpRequest`; a string literal starting with `file:`,
  `http:` or `https:`; an `import Quickshell.Io` (inside `Rachi.Ui` the import rules report that one).
- `js-function-length`: a `function` whose text, from the keyword to its closing brace, is over 15 lines.
- `js-loop`: a loop anywhere in the file, in a function or in a binding: `for (` or `while (`, or a call of
  `.forEach`, `.map`, `.filter`, `.reduce`, `.reduceRight`, `.some`, `.every`, `.flatMap`, `.find`,
  `.findIndex`. Operationally «a loop over model data» is any loop: QML has no data of its own that is not
  model data, so lists are drawn by a model/`Repeater` or filled by Rust.
- Exempt from the two JS rules only: `qml/tests/` and `tst_*.qml` (tests are not shipped).
- Exempt from `js-loop` only: the layout containers of `Rachi.Ui` (`LAYOUT_CONTAINERS` in `crates/rachi-qml-lint/src/boundary.rs`,
  one file: `qml/Rachi/Ui/BarPanel.qml`). Placing children it does not know means summing their widths; that is drawing,
  not work over model data, and `Rachi.Ui` cannot hand it to Rust. Every other component is still refused a loop.
- Exception list (`HOST_ADAPTERS` in `crates/rachi-qml-lint/src/boundary.rs`, the paths below, exempt from every rule of this group):
  `qml/experiments/FixtureHost.qml` (the fixture host, reads `Theme.json` through `XMLHttpRequest`) and
  `qml/experiments/shell/ShellHost.qml` (the shell adapter, `Quickshell.Io.Socket`). Their key-walk loop in
  `fill` conflicts with ADR-0018 p. 7 and is kept passing only by this list: 05.2 open question 4, variant (a),
  waiting for the owner. Variant (b) (typed setters generated from `Theme.json`, M2 T21) removes the loop and
  then the adapters should lose the loop exemption. The others (`LockHost.qml`, `IpcClient.qml`, `PluginHost.qml`, `ThemeHost.qml` with the generated `ThemeFill.qml`, `I18nHost.qml`, `BarSettings.qml`) are host adapters in the sense of the list above and hold no key-walk loop.

Literals, only in files of `Rachi.Ui` (`qml/Rachi/Ui/*.qml`; version numbers on `import` lines are skipped):

- `numeric-literal`: any number except 0 and 1 (in any context: indexes, flags, `opacity: 0|1`, `scale: 1`; the
  value counts, so `1.0` is fine) and except `24` or `44` when it is the whole value of `width`, `height`,
  `implicitWidth`, `implicitHeight`, `minimumWidth` or `minimumHeight` (also `Layout.minimumHeight`): the
  accessibility minima. `width: 24 * 2` is a finding.
- `horizontal-x`: a binding `x: ...` or an assignment `item.x = ...`/`+=`/`-=`; reading `item.x` and the
  anchors `left`, `right`, `horizontalCenter` are not findings.
- `direction-compare`: `Qt.LeftToRight` or `Qt.RightToLeft` next to `==`, `===`, `!=`, `!==`.
- `user-string-literal`: a string literal at the top level of the value of `text`, `title`, `subtitle`, `label`,
  `description`, `placeholder`, `placeholderText`, `helperText`, `errorText`, `hint`, `body`, `detail`, `value`,
  `valueText`, `actionText`, `stateText`, `noneLabel`, `badge`, `disabledReason`, `accessibleName`,
  `Accessible.name`, `Accessible.description` or `ToolTip.text` (23.2). A string inside `I18n.t(...)` (or any
  parentheses) is deeper and passes; `ok ? "a" : "b"` is a finding.
- `qt-translation`: `qsTr`, `qsTrId`, `qsTranslate`, `QT_TR_NOOP`, `QT_TRID_NOOP`.

Accessibility, only in files of `Rachi.Ui` (components README, rule 5 and API convention 2):

- Interactive, operationally: the file contains `MouseArea`, `TapHandler`, `TextInput` or `TextEdit` written
  without a prefix; a `QtQuick.Controls.Basic` type written with its prefix (`Basic.Button`, `Basic.TextField`,
  `Control`, `AbstractButton`, `ToolButton`, `TabButton`, `CheckBox`, `RadioButton`, `Switch`, `Slider`,
  `RangeSlider`, `Dial`, `SpinBox`, `ComboBox`, `TextArea`, `ItemDelegate`, `SwipeDelegate`, `MenuItem`); or
  `activeFocusOnTab: true`. A bare `Button` or `TextField` is a `Rachi.Ui` component, checked in its own file.
  The root and any child count; the rule is per file (one component per file).
- `interactive-without-accessible`: an interactive file that never sets `Accessible.role:` or `Accessible.name:`.
- `accessible-name-source` (the required-name check): `Accessible.name` must be bound to the identifier
  `accessibleName` alone, and the file must declare `property <type> accessibleName` (also
  `required property`). Source: components README, API convention 2, «accessible name is called
  `accessibleName`»; `label`, `text` or `I18n.t(...)` directly in `Accessible.name` is a finding. The
  open-decisions T37 question (is `required` usable as a property name) was measured on Qt 6.12.1:
  `property int required` loads and `qmllint` accepts it, so no rule forbids it; but `enum Required { Required, ... }`
  draws `enum-entry-matches-enum`, so the enum type must not be called `Required` (fixture `clean_accessible` uses
  `Requirement`).
- Out of scope of every `Rachi.Ui` rule: `qml/Rachi/Ui/testing/` (test helpers: loops, numbers and strings are
  allowed there; `qmllint` still runs on them). A `Rachi.Ui` file may not import from it (`import-not-allowed`).

Not scanned: `.js` files (the loop and boundary rules read `.qml` only) and comments.

Plugins of the repository: the directories of `rachi_qml_lint::REPO_PLUGIN_DIRS` (empty now: no plugin ships from
the repository yet) are walked too, their `.qml`, `.js` and `.mjs` files read with the plugin rules (the runtime
boundary with no exemption by path), and kept from `qmllint`, which cannot resolve what the shell gives a plugin.

## The isolation guard

`tests/host_isolation.rs` is not a test of this tool: it reads the tests and the scripts of the whole
repository and fails when one starts `dbus-daemon`, Quickshell, `qmltestrunner` or a compositor outside the
helpers of [tests/support](../../tests/support/README.md) and `scripts/lib/isolate.sh`. It lives here
because this package is the one every change runs. It reads text and starts nothing.

## Check

```
cargo test -p rachi-dev
mise run deps && mise run lint
```
