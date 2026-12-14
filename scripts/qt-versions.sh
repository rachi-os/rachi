#!/usr/bin/env bash
# Prints the version of every Qt tool the QML work needs, or why one is missing.
# Meant to run inside the development container (mise run qt-versions).
set -uo pipefail

qt_bin=/usr/lib/qt6/bin
status=0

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
report qmltestrunner env QT_QPA_PLATFORM=offscreen "$qt_bin/qmltestrunner" -help
report quickshell quickshell --version
exit "$status"
