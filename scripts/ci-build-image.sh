#!/usr/bin/env bash
# Builds the test image from the working copy: the programs, the `rachi`,
# `rachi-mod-wm-niri` and `rachi-mod-shell-rachi` packages and the live image around them. Runs as root in an Arch container with the
# repository mounted, which is what the `iso` workflow makes of it: mkarchiso
# needs real root, because a rootless container cannot mount devtmpfs for its
# chroot.
#
#   ci-build-image.sh <out-dir>
#
#   CARGO_TARGET_DIR   where the programs are built (/tmp/target by default)
#   RUSTC_WRAPPER=sccache, SCCACHE_DIR   set by the workflow: crates come from its cache
#
# Everything the image is made of is read here or in what this script calls; the
# workflow keys the finished image by those files (scripts/iso-build.sh,
# scripts/build-package.sh, this script, distributions/arch and the sources).
set -euo pipefail

out_dir="${1:?usage: ci-build-image.sh <out-dir>}"
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-/tmp/target}"
export CARGO_TARGET_DIR="$target"
packages="$(mktemp -d)"

pacman -Syu --noconfirm --needed rust archiso cmake sccache
cargo build --release -p rachi-testagent -p rachi-install \
    -p rachi -p rachi-snapboot -p rachi-pkgd -p rachi-inputd -p rachi-lock-auth -p rachi-lock-bridge -p rachi-idled -p rachi-notifyd -p rachi-launcherd \
    -p rachi-pkg-backend-flatpak -p rachi-pkg-backend-mise -p rachi-pkg-backend-oci \
    -p rachi-niri-bridge
cargo build --release --locked --manifest-path apps/agentctl/Cargo.toml -p agentctl
scripts/build-package.sh "$target/release" "$packages"
scripts/iso-build.sh rachios "$out_dir" \
    --installer "$target/release/rachi-install" --packages "$packages" \
    --test-agent "$target/release/rachi-testagent"
# What the cache saved (the workflow sets RUSTC_WRAPPER); never a reason to fail.
sccache --show-stats || true
