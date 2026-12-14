# rachi-dev

Developer tooling of the monorepo: the checks that keep its structure honest.

## Commands

| Command | Does |
|---|---|
| `rachi-dev deps` | checks the dependency rule: libraries in `crates/` never depend on binaries in `tools/`, a binary never on a binary; nothing at all on `rachi-niri-bridge`, the repository's only GPL code (ADR-0062); `niri-ipc` only in that bridge |
| `rachi-dev lint [--root <dir>]` | the isolation lint: literal system paths only in the platform crates |
| `rachi-dev qml-lint [--root <dir>]` | QML under `qml/`: the import rules of `Rachi.Ui` (only `QtQuick`, `QtQuick.Controls.Basic`, `QtQuick.Layouts`, `QtQuick.Effects`; the singletons `Theme`, `I18n`, `Surfaces` only `QtQuick`; never `Rachi.*` or `Quickshell*`), then `qmllint` with every warning an error |
| `rachi-dev affected [--base <rev>] [--files …]` | which packages and tests a change touches, for running only those |
| `rachi-dev schema <errors\|deps\|lint\|affected>` | the JSON Schema of a command's output, or the error table |

Every command takes `--json` and follows the agent contract of `rachi-agent`.

## qml-lint and Qt

The import rules are read in Rust and need no Qt. `qmllint` is found through `qmake6 -query QT_INSTALL_BINS`;
without it that half is skipped with a report (`qmllint: skipped`, exit 0), and `REQUIRE_QT=1` (CI) turns the skip
into a finding (exit 4). `qmllint` runs with `-I qml` over every `.qml` file except `qml/experiments/shell/`
(it needs a built plugin and Quickshell). The one message that is not an error is Qt 6.12's «not declared as
singleton in qmldir but using pragma Singleton», only for the three singleton files. Test fixtures, one tree per
violation, are in `tests/qml_lint_fixtures/`; the import rules are tested without Qt, the `qmllint` tests run
where `qmake6` exists. The QML tests themselves run with `mise run qmltest` (`scripts/qmltest.sh`).

## Check

```
cargo test -p rachi-dev
mise run deps && mise run lint
```
