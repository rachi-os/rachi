#!/usr/bin/env bash
# Installs a system from a test image in a VM, puts `rachi`, the package daemon
# and the privileged helper built from the working copy into it and runs the
# scenarios of crates/rachi-vmtest/tests/pkg.rs. The guest has no network: its
# packages come from the disk scripts/pkg-fixtures.sh makes.
# Runs where QEMU and OVMF are available: inside the development container.
#
#   vmtest-pkg.sh <image.iso> <pkg-fixtures.img> [<test filter>...]
#
#   VMTEST_INSTALLED=<dir>  keep the installed machine there: the next run goes
#                           back to its saved state instead of installing again
#   VMTEST_PREBUILT=<dir>   build nothing: take the programs and the test binary
#                           from what scripts/vmtest-prebuild.sh made there
set -euo pipefail

usage="usage: vmtest-pkg.sh <image.iso> <pkg-fixtures.img> [<test filter>...]"
VMTEST_ISO="$(realpath "${1:?$usage}")"
VMTEST_FIXTURES="$(realpath "${2:?$usage}")"
export VMTEST_ISO VMTEST_FIXTURES
cd "$(dirname "$0")/.."
# shellcheck source=scripts/vmtest-lib.sh
source scripts/vmtest-lib.sh
[ -w /dev/kvm ] || { echo "/dev/kvm is not writable, falling back to emulation (slow)" >&2; export VMTEST_NO_KVM=1; }

ovmf_dir="${VMTEST_OVMF_DIR:-/usr/share/edk2/x64}"
export VMTEST_OVMF_CODE="$ovmf_dir/OVMF_CODE.4m.fd" VMTEST_OVMF_VARS="$ovmf_dir/OVMF_VARS.4m.fd"
# The release build: it has none of the hidden test switches.
vmtest_release -p rachi -p rachi-pkgd -p rachi-pkg-backend-flatpak \
    -p rachi-pkg-backend-mise -p rachi-pkg-backend-oci -p rachi-pkg-backend-mem
export VMTEST_PROGRAMS="$VMTEST_RELEASE_DIR"

if [ -z "${VMTEST_INSTALLED-}" ]; then
    VMTEST_INSTALLED="$(mktemp -d)"
    trap 'rm -rf "$VMTEST_INSTALLED"' EXIT
fi
export VMTEST_INSTALLED
vmtest_run pkg --ignored --nocapture --test-threads=1 "${@:3}"
