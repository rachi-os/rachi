#!/usr/bin/env python3
"""Shards of the VM scenarios for the `iso` workflow.

  ci-shards.py matrix   print the matrix of the `vm` job of the workflow as JSON
  ci-shards.py matrix adopt   the same for the `vm-adopt` job: the shards that need the stock Arch disks
  ci-shards.py check    fail when a scenario is in no shard, in two, or left out without a reason

The scenarios are the `#[ignore]` tests of crates/rachi-vmtest/tests/*.rs and the tests
`#[vmtest(shell = [...])]` makes of a scenario with the shell axis, read from the source. One shard is one machine of the runner: it installs a system and runs the
scenarios listed for it, which share that installation. The free plan runs 20 jobs
at once, so SHARDS stays at 17 or fewer, balanced by the times measured in CI; a new
scenario must be put into a shard (the check says so). A scenario that is not run is
listed with its reason (LEFT_OUT).
"""

import json
import re
import sys
from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent.parent / "crates/rachi-vmtest/tests"
PREBUILT = "out/prebuilt"
IMAGE = "out/*.iso"
ADOPT_FIXTURES = "out/adopt"

# The script that runs the scenarios, and the test files of the scenarios it runs.
SCRIPTS = {
    "adopt": ("scripts/vmtest-adopt.sh", ["adopt"]),
    "agentctl": ("scripts/vmtest-agentctl.sh", ["agentctl"]),
    "boot": ("scripts/vmtest-boot.sh", ["boot"]),
    "core": ("scripts/vmtest-core.sh", ["core"]),
    "live": ("scripts/vmtest-live.sh", ["live", "install", "wm", "shell", "session", "lock", "idle", "plugin", "surfaces", "frame"]),
    "pkg": ("scripts/vmtest-pkg.sh", ["pkg"]),
}
# Test files that the image workflow does not run, and who does.
OTHER_RUNNER = {"selfcheck": "scripts/vmtest.sh, the `vmtest` job of ci.yml"}
# The firmwares a scenario of the file runs on.
FIRMWARES = {
    "adopt": ("uefi",),
    "agentctl": ("uefi",),
    "boot": ("uefi", "bios"),
    "core": ("uefi", "bios"),
    "frame": ("uefi",),
    "idle": ("uefi",),
    "install": ("uefi",),
    "live": ("uefi", "bios"),
    "lock": ("uefi",),
    "pkg": ("uefi",),
    "plugin": ("uefi",),
    "session": ("uefi",),
    "shell": ("uefi",),
    "surfaces": ("uefi",),
    "wm": ("uefi",),
}
# Scenarios that also run on a firmware outside FIRMWARES.
EXTRA = [("install", "install_hibernate_resume", "bios"), ("install", "install_first_login", "bios")]
# (file, scenario, firmware or "*") -> why it is not run.
LEFT_OUT = {
    ("core", "tx_rollback_other_kernel", "*"): "VMTEST_OTHER_KERNEL names no second kernel package",
    ("core", "tx_rollback_secure_boot", "bios"): "BIOS has no Secure Boot",
    ("core", "bios_loader_refuses_a_damaged_side_file", "uefi"): "it is about the BIOS boot loader",
    # The shortest shard installs on BIOS; install_erase_uefi covers the installation on UEFI.
    ("install", "install_first_login", "uefi"): "the first login does not depend on the firmware: it runs once, on BIOS",
}

BIOS = {"VMTEST_FIRMWARE": "bios"}
# vmtest-live.sh starts the live image on VMTEST_FIRMWARES (the installations are on UEFI
# whatever it says, but for VMTEST_INSTALL_FIRMWARE).
LIVE_UEFI = {"VMTEST_FIRMWARES": "uefi"}
LIVE_BIOS = {"VMTEST_FIRMWARES": "bios"}
INSTALLS_ONLY = {"VMTEST_FIRMWARES": ""}
# The live image on UEFI for the scenarios named, then the installations on BIOS.
LIVE_UEFI_INSTALLS_ON_BIOS = {"VMTEST_FIRMWARES": "uefi", "VMTEST_INSTALL_FIRMWARE": "bios"}

# Measured per shard in CI (run 49076023269, setup and one install included, ~4.5
# min of it): three boot scenarios in one shard took 12-13 min, bootcount_fallback
# with bootcount_hung_boot 11-12, tx_rollback_power_cut with the two doctor
# scenarios on BIOS 12.4; everything else 4-10. The shards are cut so that none
# should pass ~10 min.
# Each entry: script, the variables that put it on a firmware, its scenarios.
SHARDS = [
    ("boot", {}, ["bootcount_fallback"]),
    ("boot", {}, ["bootcount_hung_boot", "esp_power_loss"]),
    ("boot", {}, ["bootcount_resume_not_counted", "disk_hibernate_from_snapshot_denied"]),
    ("boot", {}, ["snapshot_confirm_rollback", "boot_last_good_entry"]),
    ("boot", BIOS, ["bootcount_fallback"]),
    ("boot", BIOS, ["bootcount_hung_boot", "esp_power_loss"]),
    ("boot", BIOS, ["bootcount_resume_not_counted", "disk_hibernate_from_snapshot_denied"]),
    ("boot", BIOS, ["snapshot_confirm_rollback", "boot_last_good_entry"]),
    ("core", {}, ["tx_rollback_power_cut", "doctor_clean", "doctor_fix_stray_image"]),
    ("core", {}, ["tx_rollback_root", "tx_rollback_secure_boot", "fs_contract_btrfs"]),
    ("core", BIOS, ["tx_rollback_power_cut"]),
    ("core", BIOS, ["doctor_clean", "doctor_fix_stray_image", "tx_rollback_root", "fs_contract_btrfs", "bios_loader_refuses_a_damaged_side_file"]),
    ("live", LIVE_UEFI, ["live_boots_rachios", "wm_contract_niri", "layout_modes", "shell_packages_present", "shell_none_boots_to_session", "shell_rachi_boots_to_session", "session_units_stay_in_our_session", "shell_none_session_lock_idle", "shell_rachi_session_lock_idle", "session_lock_logind", "shell_none_session_lock_before_sleep", "shell_rachi_session_lock_before_sleep", "kit_idle_ac_battery", "install_erase_uefi", "install_hibernate_resume"]),
    # The lock screen has a shard of its own, shared with the rights of plugins, the surfaces of
    # the shell, the binds of the session and the frame budget: sixteen machines with a session, no installation. The frame
    # budget runs last and alone on the runner (its file has one scenario).
    ("live", LIVE_UEFI, ["shell_none_lock_client_crash", "shell_rachi_lock_client_crash", "shell_rachi_lock_shell_crash", "shell_none_lock_attempt_backoff", "shell_rachi_lock_attempt_backoff", "shell_none_session_binds", "shell_rachi_session_binds", "shell_none_session_lock_password_isolation", "shell_rachi_session_lock_password_isolation", "shell_none_plugin_permission_denied", "shell_rachi_plugin_permission_denied", "shell_none_shell_smoke", "shell_rachi_shell_smoke", "shell_none_two_outputs_are_listed_by_wm_outputs", "shell_rachi_two_outputs_are_listed_by_wm_outputs", "shell_rachi_ui_frame_budget"]),
    ("live", LIVE_BIOS, ["live_boots_rachios", "install_erase_bios", "install_resume_bios_initramfs"]),
    ("live", INSTALLS_ONLY, ["install_secure_boot", "install_luks", "install_resume_after_failure"]),
    # The shortest shard (3.8 and 4.3 min in runs 50237530656 and 50233269311) also runs the notifications
    # end to end, one machine with a session: both session shards on UEFI took 13.5-14.5 min. The first
    # login of an installed system is one more installation with a session, here for the same reason.
    ("live", LIVE_UEFI_INSTALLS_ON_BIOS, ["notifications_end_to_end", "install_hibernate_resume", "install_first_login"]),
    # One shard since the lock screen took a runner (8.0 and 6.9 min as two in run 49477529016,
    # with the same setup in each): 20 is all a wave has.
    ("pkg", {}, ["pkg_pacman_tx", "polkit_pkg_denied", "pkg_sync_idempotent", "pkg_backend_crash_mid_install", "pkg_reboot_guard", "pkg_module_disabled_sync", "module_enable_tx", "pkg_all_backends"]),
    ("agentctl", {}, ["agentctl_fake_account"]),
    # No image is installed here: the disks are the stock systems, so the shard is
    # shorter than its six scenarios say. It runs in the `vm-adopt` job. A second adopt shard
    # would be the 21st: one wave has 20 runners.
    ("adopt", {}, ["adopt_arch_dry_run", "adopt_arch", "adopt_arch_ext4", "adopt_arch_undo", "adopt_bootloader_takeover", "adopt_bootloader_undo"]),
]
# The jobs that prepare a run end before the shards start, so the shards may
# use the 20 runners a free plan gives at once.
MAX_SHARDS = 20

IGNORED_TEST = re.compile(r"^#\[ignore\b.*\]\s*\nfn (\w+)\(", re.MULTILINE)
# A scenario with the `shell` axis: the attribute makes one test per value, shell_<value>_<function>.
SHELL_AXIS_TEST = re.compile(r"^#\[vmtest\(shell = \[([\w, ]*)\]\)\]\s*\nfn (\w+)\(", re.MULTILINE)


def scenarios_of(file):
    source = (TESTS_DIR / f"{file}.rs").read_text()
    with_axis = [f"shell_{value.strip()}_{name}" for values, name in SHELL_AXIS_TEST.findall(source) for value in values.split(",")]
    return IGNORED_TEST.findall(source) + with_axis


def owner(script, scenario):
    """The test file of the script that has the scenario, or None."""
    return next((file for file in SCRIPTS[script][1] if scenario in scenarios_of(file)), None)


def axis(file, variables):
    """The firmware a scenario of the file runs on under the variables."""
    if file in ("boot", "core"):
        return variables.get("VMTEST_FIRMWARE", "uefi")
    if file == "live":
        return variables.get("VMTEST_FIRMWARES", "uefi bios")
    if file == "install":
        return variables.get("VMTEST_INSTALL_FIRMWARE", "uefi")
    return "uefi"


def left_out(file, scenario, firmware):
    return (file, scenario, firmware) in LEFT_OUT or (file, scenario, "*") in LEFT_OUT


def tag_of(variables):
    return "-".join(value or "none" for value in variables.values()) or "uefi"


def shard_of(script, variables, names):
    environment = [f"{key}={value}" for key, value in ({"VMTEST_PREBUILT": PREBUILT} | variables).items()]
    arguments = [IMAGE]
    if script == "adopt":
        arguments = [ADOPT_FIXTURES]
    if script == "live":
        arguments.append("out/screenshots")
    if script == "pkg":
        arguments.append("out/pkg-fixtures.img")
    tag = tag_of(variables)
    return {
        "id": f"{script}-{tag}-{names[0]}",
        "name": f"{script} {tag}: {', '.join(names)}",
        "command": " ".join(["env", *environment, SCRIPTS[script][0], *arguments, *names, "--exact"]),
        "screenshots": script == "live",
        "fixtures": script == "pkg",
        "adopt": script == "adopt",
    }


def matrix(adopt=False):
    return {"include": [entry for entry in map(lambda shard: shard_of(*shard), SHARDS) if entry["adopt"] == adopt]}


def expected_runs():
    runs = {(file, name, firmware) for file, firmwares in FIRMWARES.items() for firmware in firmwares for name in scenarios_of(file)}
    runs |= set(EXTRA)
    return {run for run in runs if not left_out(*run)}


def problems():
    found = []
    for path in sorted(TESTS_DIR.glob("*.rs")):
        known = {file for _, files in SCRIPTS.values() for file in files}
        if path.stem not in known and path.stem not in OTHER_RUNNER:
            found.append(f"{path.name}: no script runs it (SCRIPTS) and no other runner is named (OTHER_RUNNER)")
    if len(SHARDS) > MAX_SHARDS:
        found.append(f"{len(SHARDS)} shards, at most {MAX_SHARDS} fit the runners of one wave")
    runs = []
    for script, variables, names in SHARDS:
        for name in names:
            file = owner(script, name)
            if file is None:
                found.append(f"shard of {script} {tag_of(variables)}: {name} is no scenario of {script}")
                continue
            run = (file, name, axis(file, variables))
            runs += [run]
            if run not in expected_runs():
                found.append(f"shard of {script} {tag_of(variables)}: {name} runs on {run[2]}, which is not expected of it")
    for run in sorted(expected_runs()):
        if runs.count(run) != 1:
            found.append(f"{run[0]}.rs {run[1]} ({run[2]}): in {runs.count(run)} shards, not one")
    for file, name, _ in [*LEFT_OUT, *EXTRA]:
        if name not in scenarios_of(file):
            found.append(f"LEFT_OUT/EXTRA: {file}.rs has no scenario {name}")
    ids = [shard["id"] for shard in matrix()["include"] + matrix(adopt=True)["include"]]
    found += [f"shard id {name} is not unique" for name in set(ids) if ids.count(name) > 1]
    return found


def main(argv):
    if argv[1:] in (["matrix"], ["matrix", "adopt"]):
        print(json.dumps(matrix(adopt=argv[1:] == ["matrix", "adopt"]), separators=(",", ":")))
        return 0
    if argv[1:] == ["check"]:
        found = problems()
        print("\n".join(found) if found else f"{len(SHARDS)} shards cover every scenario")
        return 1 if found else 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
