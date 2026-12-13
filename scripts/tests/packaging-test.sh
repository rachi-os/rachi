#!/usr/bin/env bash
# Checks what the packages are made of without makepkg: the file list of
# `rachi-mod-wm-niri`, its licence line, and that `rachi` has no bridge.
# makepkg itself runs in CI (scripts/build-package.sh).
# shellcheck disable=SC2016
set -euo pipefail
cd "$(dirname "$0")/../.."

niri_package=distributions/arch/packaging/rachi-mod-wm-niri/PKGBUILD
rachi_files=distributions/arch/packaging/files.toml
failures=0

expect() {
    local description="$1"
    shift
    if "$@" >/dev/null 2>&1; then
        echo "ok   $description"
    else
        echo "FAIL $description"
        failures=$((failures + 1))
    fi
}

expect "licence of the niri package is GPL-3.0-or-later" grep -qxF 'license=(GPL-3.0-or-later)' "$niri_package"
expect "the niri package depends on rachi and niri" grep -qxF 'depends=(rachi niri)' "$niri_package"
expect "the niri package installs the bridge to /usr/bin" grep -qF '"$pkgdir/usr/bin/rachi-niri-bridge"' "$niri_package"
expect "the niri package installs the manifest where rachi-module reads it" \
    grep -qF '"$pkgdir/usr/share/rachi/modules/wm/niri.toml"' "$niri_package"
expect "the niri package installs its licence" \
    grep -qF '"$pkgdir/usr/share/licenses/$pkgname/LICENSE"' "$niri_package"
expect "the package is named rachi-mod-wm-niri" grep -qxF 'pkgname=rachi-mod-wm-niri' "$niri_package"
expect "the manifest and the licence exist" test -f distributions/arch/packaging/modules/wm/niri.toml -a -f tools/rachi-niri-bridge/LICENSE
expect "the licence file is the GPL" grep -q 'GNU GENERAL PUBLIC LICENSE' tools/rachi-niri-bridge/LICENSE
expect "rachi has no bridge program" bash -c "! grep -q 'rachi-niri-bridge' $rachi_files"
expect "rachi does not ship the niri manifest" bash -c "! grep -q 'modules/wm/niri' $rachi_files"
expect "the rachi licence list has no GPL" bash -c "! grep -q 'GPL' distributions/arch/packaging/rachi/PKGBUILD"
expect "build-package.sh builds both packages" grep -qF 'for package in rachi rachi-mod-wm-niri' scripts/build-package.sh

[ "$failures" = 0 ] || { echo "$failures failed" >&2; exit 1; }
