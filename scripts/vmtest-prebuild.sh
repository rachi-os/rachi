#!/usr/bin/env bash
# Builds, once, what the vmtest-*.sh scripts would each build for themselves:
# the release programs of the working copy that go into a guest, the contract test
# of the snapshot trait and the test binaries of crates/rachi-vmtest. CI runs it
# in one job and hands the directory to the shards; they run with VMTEST_PREBUILT
# pointing at it and build nothing.
# Runs where the toolchain is: inside the development container.
#
#   vmtest-prebuild.sh <out-dir>
#
#   <out-dir>/release/   rachi, rachi-snapboot, rachi-pkgd, its backends, ...
#   <out-dir>/contract/  contract_btrfs
#   <out-dir>/tests/     adopt, boot, core, frame, idle, install, live, lock, pkg, plugin, agentctl, selfcheck, shell, surfaces, wm
set -euo pipefail

out_dir="$(realpath -m "${1:?usage: vmtest-prebuild.sh <out-dir>}")"
cd "$(dirname "$0")/.."
rm -rf "$out_dir"
mkdir -p "$out_dir"

# The release build: it has none of the hidden test switches.
cargo build --release --message-format=json -p rachi -p rachi-snapboot -p rachi-pkgd -p rachi-inputd -p rachi-lock-auth -p rachi-lock-bridge -p rachi-idled -p rachi-notifyd -p rachi-launcherd \
    -p rachi-pkg-backend-flatpak -p rachi-pkg-backend-mise -p rachi-pkg-backend-oci -p rachi-pkg-backend-mem \
    -p rachi-wm-contract -p rachi-niri-bridge -p rachi-wmd -p rachi-layoutd \
    | python3 -I scripts/cargo-artifacts.py "$out_dir/release"
cargo test --release --message-format=json -p rachi-snap --test contract_btrfs --no-run \
    | python3 -I scripts/cargo-artifacts.py "$out_dir/contract"
# Line tables are enough for a backtrace, and the binaries are a tenth of the size.
CARGO_PROFILE_DEV_DEBUG=line-tables-only \
    cargo test --message-format=json -p rachi-vmtest --no-run \
    | python3 -I scripts/cargo-artifacts.py "$out_dir/tests"
ls -lh "$out_dir"/*
# What the cache saved, when the container has one (DEV_SHELL_SCCACHE); not a reason to fail.
if [ -n "${RUSTC_WRAPPER-}" ]; then "$RUSTC_WRAPPER" --show-stats || true; fi
