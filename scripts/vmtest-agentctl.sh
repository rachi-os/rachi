#!/usr/bin/env bash
# Installs a system from a test image in a VM and runs the scenario of
# crates/rachi-vmtest/tests/agentctl.rs: agentctl, which the `rachi` package of
# the image holds, with a fake account. Nothing of the working copy is put into
# the guest.
# Runs where QEMU and OVMF are available: inside the development container.
#
#   vmtest-agentctl.sh <image.iso> [<test filter>...]
#
#   VMTEST_INSTALLED=<dir>  keep the installed machine there: the next run goes
#                           back to its saved state instead of installing again
#   VMTEST_PREBUILT=<dir>   build nothing: take the programs and the test binary
#                           from what scripts/vmtest-prebuild.sh made there
set -euo pipefail

VMTEST_ISO="$(realpath "${1:?usage: vmtest-agentctl.sh <image.iso> [<test filter>...]}")"
export VMTEST_ISO
cd "$(dirname "$0")/.."
# shellcheck source=scripts/vmtest-lib.sh
source scripts/vmtest-lib.sh
[ -w /dev/kvm ] || { echo "/dev/kvm is not writable, falling back to emulation (slow)" >&2; export VMTEST_NO_KVM=1; }

ovmf_dir="${VMTEST_OVMF_DIR:-/usr/share/edk2/x64}"
export VMTEST_OVMF_CODE="$ovmf_dir/OVMF_CODE.4m.fd" VMTEST_OVMF_VARS="$ovmf_dir/OVMF_VARS.4m.fd"

if [ -z "${VMTEST_INSTALLED-}" ]; then
    VMTEST_INSTALLED="$(mktemp -d)"
    trap 'rm -rf "$VMTEST_INSTALLED"' EXIT
fi
export VMTEST_INSTALLED
vmtest_run agentctl --ignored --nocapture --test-threads=1 "${@:2}"
