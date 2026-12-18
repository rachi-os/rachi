#!/bin/sh
# Runs the linter on the public scripts that run under sh, then the tests of scripts/adopt.sh, of the packaging,
# of the session configuration of niri (validated where niri is at hand) and of the shell's bar surface and bar (in a headless compositor of their own; skipped where there is none).
set -eu
cd "$(dirname "$0")/../.."
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck -x scripts/lib/isolate.sh scripts/adopt.sh scripts/tests/adopt-sh-test.sh scripts/tests/run.sh scripts/tests/packaging-test.sh scripts/tests/niri-config-test.sh distributions/arch/packaging/rachi-mod-wm-niri/rachi-niri-config scripts/build-package.sh scripts/qmltest.sh scripts/tests/qmltest-sh-test.sh scripts/design-export.sh scripts/tests/bar-surface-test.sh scripts/tests/bar-shell-test.sh
else
    echo "shellcheck is not installed, skipping it" >&2
fi
# A job that checks out the branch gets another commit than the run is for when somebody pushes meanwhile.
if grep -nE 'git fetch .*GITHUB_REF' .github/workflows/*.yml; then
    echo "a workflow checks out the tip of the branch: fetch \$GITHUB_SHA" >&2
    exit 1
fi
scripts/tests/packaging-test.sh
scripts/tests/niri-config-test.sh
scripts/tests/bar-surface-test.sh
scripts/tests/bar-shell-test.sh
exec scripts/tests/adopt-sh-test.sh
