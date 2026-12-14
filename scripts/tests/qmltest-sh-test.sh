#!/usr/bin/env bash
# Self-test of scripts/qmltest.sh: a passing sample passes, a failing sample is reported, `minimal` is refused,
# a missing Qt is a skip (a failure with REQUIRE_QT=1). The Qt parts need Qt and are skipped without it.
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.." || exit 1

script=scripts/qmltest.sh
samples=scripts/tests/qmltest
failures=0

expect() {
    local name=$1 want=$2
    shift 2
    "$@" >/dev/null 2>&1
    local got=$?
    if [ "$got" = "$want" ]; then
        echo "ok: $name"
    else
        echo "FAIL: $name (exit $got, wanted $want)"
        failures=$((failures + 1))
    fi
}

empty_path=$(mktemp -d)
trap 'rmdir "$empty_path"' EXIT
bash_bin=$(command -v bash)

expect "missing Qt is a skip" 0 env -i PATH="$empty_path" "$bash_bin" "$script"
expect "missing Qt fails with REQUIRE_QT=1" 1 env -i PATH="$empty_path" REQUIRE_QT=1 "$bash_bin" "$script"

if command -v qmake6 >/dev/null 2>&1; then
    expect "passing sample passes" 0 "$script" "$samples/pass"
    expect "failing sample is reported" 1 "$script" "$samples/fail"
    expect "minimal platform is refused" 2 env QT_QPA_PLATFORM=minimal "$script" "$samples/pass"
    expect "empty directory is an error" 1 "$script" "$empty_path"
else
    echo "skip: Qt is not installed, the runner checks were not made"
    if [ "${REQUIRE_QT:-0}" = 1 ]; then
        failures=$((failures + 1))
    fi
fi
[ "$failures" -eq 0 ]
