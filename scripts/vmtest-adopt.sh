#!/usr/bin/env bash
# Starts stock Arch systems (as archinstall lays them out, with GRUB) in a VM and runs the
# scenarios of crates/rachi-vmtest/tests/adopt.rs: `rachi adopt` of a system somebody else
# installed, its dry run, its undo and a power cut in the middle of it. No image is
# installed: each machine is a throw-away overlay over a disk of scripts/adopt-fixtures.sh,
# which stays as it was. The guest has no network: `rachi` and the packages of the session
# come from the repository disk adopt-repo.img, attached read only.
# Runs where QEMU and OVMF are available: inside the development container.
#
#   vmtest-adopt.sh <fixtures-dir> [<test filter>...]
#
#   <fixtures-dir>          what scripts/adopt-fixtures.sh made: adopt-arch-btrfs.qcow2,
#                           adopt-arch-ext4.qcow2, adopt-repo.img
#   VMTEST_PREBUILT=<dir>   build nothing: take the test binary from what
#                           scripts/vmtest-prebuild.sh made there
set -euo pipefail

usage="usage: vmtest-adopt.sh <fixtures-dir> [<test filter>...]"
VMTEST_ADOPT_FIXTURES="$(realpath "${1:?$usage}")"
export VMTEST_ADOPT_FIXTURES
cd "$(dirname "$0")/.."
# shellcheck source=scripts/vmtest-lib.sh
source scripts/vmtest-lib.sh
[ -w /dev/kvm ] || { echo "/dev/kvm is not writable, falling back to emulation (slow)" >&2; export VMTEST_NO_KVM=1; }

ovmf_dir="${VMTEST_OVMF_DIR:-/usr/share/edk2/x64}"
export VMTEST_OVMF_CODE="$ovmf_dir/OVMF_CODE.4m.fd" VMTEST_OVMF_VARS="$ovmf_dir/OVMF_VARS.4m.fd"
vmtest_run adopt --ignored --nocapture --test-threads=1 "${@:2}"
