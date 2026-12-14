#!/usr/bin/env bash
# Makes the packages `rachi` and `rachi-mod-wm-niri` of programs that are built already.
#
#   build-package.sh <programs-dir> <out-dir>
#
# Needs makepkg: runs in CI or in the development container. makepkg refuses
# to run as root, so root hands the work to `nobody`.
set -euo pipefail

usage="usage: build-package.sh <programs-dir> <out-dir>"
programs="$(realpath "${1:?$usage}")"
out_dir="$(realpath -m "${2:?$usage}")"
cd "$(dirname "$0")/.."

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$out_dir" "$work/out"
# A copy: `nobody` may not be allowed into the repository or the build directory.
# The layer sits where it sits in the repository, so a file of files.toml may come from `../../apps`.
mkdir -p "$work/repo/distributions" "$work/repo/apps"
cp -r distributions/arch "$work/repo/distributions/arch"
cp -r apps/rachi-lock "$work/repo/apps/rachi-lock"
layer="$work/repo/distributions/arch"
mkdir "$work/programs" "$work/sources"
while read -r program; do
    cp "$programs/$program" "$work/programs/"
done < <(awk '/^\[\[/ { inside = ($0 == "[[program]]") } inside && $1 == "name" { gsub(/"/, "", $3); print $3 }' \
    distributions/arch/packaging/files.toml)
cp "$programs/rachi-niri-bridge" "$work/programs/"
install -D -m 644 tools/rachi-niri-bridge/LICENSE "$work/sources/tools/rachi-niri-bridge/LICENSE"
version="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"

# --nodeps: what a package needs belongs to the installed system.
build() {
    local package="$1"
    local -a command=(env HOME="$work" RACHI_VERSION="$version" RACHI_LAYER="$layer"
        RACHI_PROGRAMS="$work/programs" RACHI_SOURCES="$work/sources"
        PKGDEST="$work/out" PKGEXT=.pkg.tar.zst makepkg --nodeps --force)
    rm -rf "$work/build"
    mkdir "$work/build"
    install -D -m 644 "distributions/arch/packaging/$package/PKGBUILD" "$work/build/PKGBUILD"
    if [ "$(id -u)" = "0" ]; then
        chown -R nobody "$work"
        chmod 755 "$work"
        (cd "$work/build" && setpriv --reuid=nobody --clear-groups "${command[@]}")
    else
        (cd "$work/build" && "${command[@]}")
    fi
}
for package in rachi rachi-mod-wm-niri; do
    build "$package"
done
cp "$work"/out/rachi-*.pkg.tar.zst "$out_dir/"
ls "$out_dir"
