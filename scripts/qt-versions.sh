#!/usr/bin/env bash
# Prints the version of every Qt tool the QML work needs, or why one is missing.
# Meant to run inside the development container (mise run qt-versions).
set -uo pipefail

qt_bin=/usr/lib/qt6/bin
status=0

# Nothing of the machine's session is in reach of the tools: scripts/lib/isolate.sh.
# shellcheck source=scripts/lib/isolate.sh
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/isolate.sh"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
isolated_env "$scratch"

report() {
    local name=$1 version_output
    shift
    if ! version_output=$("$@" 2>&1); then
        echo "$name: missing or failed: ${version_output%%$'\n'*}"
        status=1
        return
    fi
    echo "$name: ${version_output%%$'\n'*}"
}

report qmake6 qmake6 --version
report qmllint "$qt_bin/qmllint" --version
report qmltestrunner "${isolated[@]}" QT_QPA_PLATFORM=offscreen "$qt_bin/qmltestrunner" -help
report quickshell "${isolated[@]}" QT_QPA_PLATFORM=offscreen quickshell --version
exit "$status"
