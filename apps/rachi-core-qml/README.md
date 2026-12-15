# rachi-core-qml

Prototype of the `Rachi.Core` QML module on cxx-qt 0.10 (plan `m2-ui`, T2).
It has its own cargo workspace and is not a member of the root one, so the
root build and `cargo test --workspace` need no Qt (ADR-0035). Build and run
it in the development container (`mise run dev-shell`), which has Qt 6.

- `src/model.rs` - the plain model of the probe, no Qt; covered by `cargo test`.
- `src/probe.rs` - the cxx-qt bridge: QObject `Probe` with the property
  `value`, the signal `bumped(value)` and the method `bump(step)`.
- `src/theme.rs`, `src/catalog.rs`, `src/watch.rs` - no Qt: the whole-theme check and flattening (the check and
  the key list are `crates/rachi-theme`, `theme.rs` only turns its answer into text), the I18n
  catalog (read from `i18n/<locale>/probe.ftl` through `crates/rachi-i18n`: the reading, the fallback chain and
  the form of the answer are that crate's, `catalog.rs` only names the directory), the file poller; covered by `cargo test`.
- `src/theme_source.rs` - QObject `ThemeSource` (experiment 8, T4): loads and watches `Theme.json`, emits the
  checked flat theme; `host/CoreHost.qml` writes it into the `Rachi.Ui` singletons.
- `tests/same_result.rs` - `same_component_same_result_on_core_and_fixture`: compares this host with the
  QML fixture host through `qmltestrunner`; `tests/core_probe.qml` is the Core side.
- `src/serve.rs`, `src/bin/rachi-core-serve.rs` - experiment 8 part 3 (b): a Unix socket that serves the
  catalog and the checked, watched theme as JSON lines to the Quickshell adapter
  (`qml/experiments/shell/ShellHost.qml`); `tests/shell_socket.rs` compares it with the fixture host.
- Feature `dynamic-plugin` (part 3 (a)): builds `Rachi.Core` as a dynamic QML plugin (`cdylib`) that Quickshell
  and the stock Qt tools import; see `qml/experiments/shell/core-import.sh`.
- `src/main.rs` - loads a QML file and runs it: `rachi-core-qml <file.qml>`.
- `tests/check.qml` - the check: sets `value`, calls `bump`, prints both, exits
  with 0 when the signal carries 42.

```sh
mise run dev-shell
cd apps/rachi-core-qml
cargo test
QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen cargo run -q -- tests/check.qml
```

## Notes from the first build (cxx-qt 0.10.0, Qt 6.12.1)

- `cxx-qt-lib` needs the features `qt_gui` (for `QGuiApplication`) and `qt_qml`.
- `cxx-qt-build` has no `qmltyperegistrar` feature; `new_qml_module` is enough.
  It needs only `qmake6`, the Qt tools and a C++ compiler: no cmake, no clang.
- The Qt types and the module are registered by static initialisers that live
  in the crate's libraries. A binary or a test that does not name the crate
  drops them: `src/lib.rs` has `use cxx_qt_lib as _;` (else the link fails with
  `undefined symbol: cxx_qt_init_crate_cxx_qt_lib`) and `src/main.rs` has
  `use rachi_core_qml as _;` (else QML says `module "Rachi.Core" is not installed`).
- Qt prints QML `console.log` to stderr only with `QT_FORCE_STDERR_LOGGING=1`
  in the container (there is no journal); the check below sets it.

## Answer to 03.1 open question 1 (cxx-qt 0.10 with Qt Quick Test offscreen)

Observed in the dev container (Arch, Qt 6.12.1, `QT_QPA_PLATFORM=offscreen`, no
display, no GPU):

- A cxx-qt QObject (`Probe`, a Rust property, signal and invokable method)
  registered as the static QML module `Rachi.Core` works in a
  `QQmlApplicationEngine` offscreen: QML sets `value`, calls `bump(2)`, receives
  `bumped(42)` and exits with 0. The model logic also runs under plain
  `cargo test` with no Qt.
- The stock `qmltestrunner` works offscreen too (`-help` runs), but it is a
  separate Qt binary: it cannot see a module that is linked statically into
  the Rust binary. A Qt Quick Test run of `Rachi.Core` therefore needs a Rust
  test binary that owns the engine (as `src/main.rs` does) or a dynamic module
  plugin, which cxx-qt supports only with its CMake integration. Plan for the
  first: QML tests of UI logic run in our own binary, `qmltestrunner` is kept
  for pure-QML components that do not import `Rachi.Core`.
