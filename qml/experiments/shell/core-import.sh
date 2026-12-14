#!/usr/bin/env bash
# Experiment 8 part 3 (a): builds Rachi.Core as a dynamic QML plugin and lets Quickshell import it.
# Run in the dev container from the repository root: scripts/dev-shell.sh qml/experiments/shell/core-import.sh
set -euo pipefail
crate=apps/rachi-core-qml
plugin_target="$PWD/$crate/target/plugin"
modules="$plugin_target/qml"

(cd "$crate" && CARGO_TARGET_DIR="$plugin_target" cargo build -q --lib --features dynamic-plugin)

# The layout Qt expects: <import path>/Rachi/Core/{qmldir, plugin.qmltypes, lib<plugin name>.so}.
rm -rf "$modules" && mkdir -p "$modules/Rachi/Core"
cp "$plugin_target"/cxxqt/qml_modules/Rachi/Core/{qmldir,plugin.qmltypes} "$modules/Rachi/Core/"
cp "$plugin_target/debug/librachi_core_qml.so" "$modules/Rachi/Core/libRachi_Core.so"

runtime="$(mktemp -d)"
log="$runtime/quickshell.log"
trap 'rm -rf "$runtime"' EXIT
XDG_RUNTIME_DIR="$runtime" QS_DISABLE_CRASH_HANDLER=1 QT_QPA_PLATFORM=offscreen QML_IMPORT_PATH="$modules" \
    timeout -s KILL 30 quickshell --no-color -p qml/experiments/shell/core-import.qml >"$log" 2>&1 </dev/null || true
grep -q "CORE_IMPORT bumped 42" "$log" && echo "OK: Quickshell imported the dynamic Rachi.Core and Rust answered 42" || { cat "$log"; exit 1; }

# The stock tools see a dynamic module, unlike the static one.
"$(qmake6 -query QT_INSTALL_BINS)/qmllint" -I "$modules" -I qml qml/experiments/shell/core-import.qml 2>&1 | grep -i "Rachi.Core\|Probe" || echo "qmllint: no complaint about Rachi.Core"
