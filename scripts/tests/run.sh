#!/bin/sh
# Runs the linter on the public scripts that run under sh, then the tests of scripts/adopt.sh.
set -eu
cd "$(dirname "$0")/../.."
if command -v shellcheck >/dev/null 2>&1; then
    shellcheck scripts/adopt.sh scripts/tests/adopt-sh-test.sh scripts/tests/run.sh
else
    echo "shellcheck is not installed, skipping it" >&2
fi
exec scripts/tests/adopt-sh-test.sh
