#!/usr/bin/env bash
# Runs every qml/**/tst_*.qml with qmltestrunner, offscreen (17.2). Meant for the development container
# (mise run qmltest). Without Qt it prints a skip and exits 0; REQUIRE_QT=1 (CI) turns the skip into a failure.
# Usage: scripts/qmltest.sh [directory ...]   (default: qml/ of the repository)
set -uo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

missing_qt() {
    echo "qmltest: $1" >&2
    if [ "${REQUIRE_QT:-0}" = 1 ]; then
        echo "qmltest: REQUIRE_QT=1, a missing Qt is a failure" >&2
        exit 1
    fi
    echo "qmltest: SKIPPED, nothing was tested" >&2
    exit 0
}

command -v qmake6 >/dev/null 2>&1 || missing_qt "qmake6 not found"
qt_bin=$(qmake6 -query QT_INSTALL_BINS 2>/dev/null) || missing_qt "qmake6 -query failed"
runner="$qt_bin/qmltestrunner"
[ -x "$runner" ] || missing_qt "qmltestrunner not found in $qt_bin"

case "${QT_QPA_PLATFORM:-}" in
minimal*)
    echo "qmltest: QT_QPA_PLATFORM=minimal refused, the minimal platform has no geometry (spec 17.2)" >&2
    exit 2
    ;;
esac
# Nothing of the machine's session is in reach of a test: scripts/lib/isolate.sh.
# shellcheck source=scripts/lib/isolate.sh
. "$root/scripts/lib/isolate.sh"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
isolated_env "$scratch"

if [ "$#" -eq 0 ]; then
    set -- "$root/qml"
fi

tests=()
while IFS= read -r file; do
    tests+=("$file")
done < <(find "$@" -type f -name 'tst_*.qml' | sort)
if [ "${#tests[@]}" -eq 0 ]; then
    echo "qmltest: no tst_*.qml under $*" >&2
    exit 1
fi

status=0
for file in "${tests[@]}"; do
    echo "qmltest: $file"
    "${isolated[@]}" QT_QPA_PLATFORM=offscreen QML_XHR_ALLOW_FILE_READ=1 "$runner" -import "$root/qml" -input "$file" || status=1
done
exit "$status"
