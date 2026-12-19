#!/usr/bin/env bash
# Boots a test live image in a VM and checks that it reaches a working session,
# carries what the shell needs, stays locked when the lock screen dies and is locked by the idle daemon,
# gives a plugin service only the rights of its manifest, keeps the session when the shell or a plugin
# service dies, gives the shell a surface on every output and draws the frame after an input within
# the budget (the half of ui_frame_budget about the cold start of rachi-hub is NOT RUN: there is no
# rachi-hub), then installs from it on empty disks and boots what was installed. The
# installations run on UEFI but the two that are about a BIOS machine
# (install_erase_bios, install_resume_bios_initramfs): those start SeaBIOS
# and look at what was installed with `rachi` built from the working copy.
# Runs where QEMU and OVMF are available: inside the development container.
#
#   vmtest-live.sh <image.iso> [<screenshot-dir>] [<test filter>...]
#
#   VMTEST_INSTALLER=1  install with rachi-install built from the working copy
#                       instead of the one in the image
#   VMTEST_KILL_AFTER=N  install_resume_after_failure kills the package manager
#                       once N packages are recorded (30 by default)
#   VMTEST_FIRMWARES="uefi bios"  the firmwares the live image is started on
#                       (both by default; empty for none)
#   VMTEST_INSTALL_FIRMWARE=bios  the firmware of the installations that are
#                       not about one firmware (UEFI by default):
#                       install_hibernate_resume runs on either
#   VMTEST_PREBUILT=<dir>   build nothing: take the programs and the test binary
#                           from what scripts/vmtest-prebuild.sh made there
set -euo pipefail

iso="$(realpath "${1:?usage: vmtest-live.sh <image.iso> [<screenshot-dir>]}")"
screenshots="$(realpath -m "${2:-.}")"
cd "$(dirname "$0")/.."
# shellcheck source=scripts/vmtest-lib.sh
source scripts/vmtest-lib.sh
mkdir -p "$screenshots"
[ -w /dev/kvm ] || { echo "/dev/kvm is not writable, falling back to emulation (slow)" >&2; export VMTEST_NO_KVM=1; }

ovmf_dir="${VMTEST_OVMF_DIR:-/usr/share/edk2/x64}"
export VMTEST_ISO="$iso" VMTEST_SCREENSHOT_DIR="$screenshots"
export VMTEST_OVMF_CODE="$ovmf_dir/OVMF_CODE.4m.fd" VMTEST_OVMF_VARS="$ovmf_dir/OVMF_VARS.4m.fd"
# The Secure Boot build; with the empty variable store it starts in Setup Mode.
export VMTEST_OVMF_SECBOOT_CODE="$ovmf_dir/OVMF_CODE.secboot.4m.fd"
vmtest_installer_refused
if [ -n "${VMTEST_INSTALLER-}" ]; then
    vmtest_release -p rachi-install
    export VMTEST_INSTALLER="$VMTEST_RELEASE_DIR/rachi-install"
fi
# `rachi` is no package yet: the BIOS scenarios put this one into the system.
# The test-only programs of the window manager contract and the daemons of the layout go into the guest
# of wm_contract_niri and layout_modes; the daemon and the test-only privileged side of
# plugin_permission_denied too; the daemon lists the outputs of two_outputs_are_listed_by_wm_outputs.
vmtest_release -p rachi -p rachi-wm-contract -p rachi-niri-bridge -p rachi-wmd -p rachi-layoutd
export VMTEST_RACHI="$VMTEST_RELEASE_DIR/rachi" VMTEST_PROGRAMS="$VMTEST_RELEASE_DIR"
for firmware in ${VMTEST_FIRMWARES-uefi bios}; do
    echo "== the live image on $firmware"
    VMTEST_FIRMWARE="$firmware" vmtest_run live --ignored --nocapture "${@:3}"
    # The session of the live image has no firmware of its own: UEFI is enough.
    if [ "$firmware" = uefi ]; then
        VMTEST_FIRMWARE=uefi vmtest_run wm --ignored --nocapture "${@:3}"
        # What the image carries for the shell and the lock, asked of the live system itself, and the
        # contract of the kind `shell`, with shell.rachi enabled and in the state without a shell.
        VMTEST_FIRMWARE=uefi vmtest_run shell --ignored --nocapture "${@:3}"
        # Our units of the session stay in our session: the target, its mask, the variable that holds
        # off the units of another desktop (ADR-0069).
        VMTEST_FIRMWARE=uefi vmtest_run session --ignored --nocapture "${@:3}"
        # The lock screen: locked whatever dies, opened by the right password only, closed for
        # minutes after wrong ones, and with nothing for another program of the user to send a
        # password to.
        VMTEST_FIRMWARE=uefi vmtest_run lock --ignored --nocapture "${@:3}"
        # The idle daemon: locked after the idle time, before sleep and when logind asks, by the
        # timeouts of the power source.
        VMTEST_FIRMWARE=uefi vmtest_run idle --ignored --nocapture "${@:3}"
        # The rights of plugins: a plugin service gets what its manifest declares and no other,
        # asked of the privileged side, with and without a shell.
        VMTEST_FIRMWARE=uefi vmtest_run plugin --ignored --nocapture "${@:3}"
        # The shell in a running session: a surface on every output, also on one plugged in later,
        # and the session kept when the shell or a plugin service is killed; notifications end to end.
        VMTEST_FIRMWARE=uefi vmtest_run surfaces --ignored --nocapture "${@:3}"
        # ui_frame_budget, the part of CI: an input gets its frame within 50 ms at the effect level
        # `none`, drawn by llvmpipe. Last of the session scenarios, so no other machine runs beside it.
        VMTEST_FIRMWARE=uefi vmtest_run frame --ignored --nocapture "${@:3}"
        echo "ui_frame_budget: NOT RUN: cold start of rachi-hub within 800 ms (rachi-hub does not exist)"
    fi
done
export VMTEST_FIRMWARE="${VMTEST_INSTALL_FIRMWARE:-uefi}"
# Each installation has a machine of its own with 4 GiB: one at a time.
vmtest_run install --ignored --nocapture --test-threads=1 "${@:3}"
