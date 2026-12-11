#!/usr/bin/env bash
# Makes the `rachi` package of programs that are built already.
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
mkdir -p "$out_dir" "$work/out" "$work/build"
# A copy: `nobody` may not be allowed into the repository or the build directory.
cp -r distributions/arch "$work/layer"
install -D -m 644 distributions/arch/packaging/rachi/PKGBUILD "$work/build/PKGBUILD"
mkdir "$work/programs"
while read -r program; do
    cp "$programs/$program" "$work/programs/"
done < <(awk '/^\[\[/ { inside = ($0 == "[[program]]") } inside && $1 == "name" { gsub(/"/, "", $3); print $3 }' \
    distributions/arch/packaging/files.toml)
version="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"

# --nodeps: what the package needs belongs to the installed system.
command=(env HOME="$work" RACHI_VERSION="$version" RACHI_LAYER="$work/layer" RACHI_PROGRAMS="$work/programs"
    PKGDEST="$work/out" PKGEXT=.pkg.tar.zst makepkg --nodeps --force)
if [ "$(id -u)" = "0" ]; then
    chown -R nobody "$work"
    chmod 755 "$work"
    (cd "$work/build" && setpriv --reuid=nobody --clear-groups "${command[@]}")
else
    (cd "$work/build" && "${command[@]}")
fi
cp "$work"/out/rachi-*.pkg.tar.zst "$out_dir/"
ls "$out_dir"
