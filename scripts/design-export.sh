#!/usr/bin/env bash
# Writes the review snapshots of the gallery (spec 17.2 view 2) to design/exports/<Component>/<id>.png:
# offscreen, software rendering, the list of qml/gallery/SnapshotCase.qml. The repository does not keep the
# pictures (design/exports is ignored); `qmltest` draws the same list and writes nothing.
# Usage: scripts/design-export.sh
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
command -v qmake6 >/dev/null 2>&1 || { echo "design-export: qmake6 not found" >&2; exit 1; }
runner="$(qmake6 -query QT_INSTALL_BINS)/qmltestrunner"
[ -x "$runner" ] || { echo "design-export: qmltestrunner not found" >&2; exit 1; }

# One directory per gallery page: the snapshot list names them by component.
while IFS= read -r page; do
    mkdir -p "$root/design/exports/$(basename "$page" Page.qml)"
done < <(find "$root/qml/gallery/pages" -name '*Page.qml' | sort)

# Nothing of the machine's session is in reach of the runner: scripts/lib/isolate.sh.
# shellcheck source=scripts/lib/isolate.sh
. "$root/scripts/lib/isolate.sh"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
isolated_env "$scratch"
"${isolated[@]}" QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QML_XHR_ALLOW_FILE_READ=1 "$runner" -import "$root/qml" -input "$root/qml/gallery/export-snapshots.qml"
find "$root/design/exports" -name '*.png' | sort | sed "s|^$root/||"
