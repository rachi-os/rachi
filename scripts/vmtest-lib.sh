# shellcheck shell=bash disable=SC2034
# Sourced by the vmtest-*.sh scripts, from the repository root.
#
# Where the programs and the scenario binaries come from. By default they are
# built here with cargo. With VMTEST_PREBUILT=<dir> nothing is built: they are
# taken from what scripts/vmtest-prebuild.sh made there, which is how CI builds
# them once for all its shards.

# vmtest_release <cargo build arguments...>
# Sets VMTEST_RELEASE_DIR to the directory of the release programs.
vmtest_release() {
    if [ -n "${VMTEST_PREBUILT-}" ]; then
        VMTEST_RELEASE_DIR="$(vmtest_prebuilt_dir)/release"
    else
        cargo build -q --release "$@"
        VMTEST_RELEASE_DIR="$(realpath "${CARGO_TARGET_DIR:-target}/release")"
    fi
}

# vmtest_contract
# Sets VMTEST_CONTRACT to the contract test of the snapshot trait, which runs on
# the guest's own btrfs.
vmtest_contract() {
    if [ -n "${VMTEST_PREBUILT-}" ]; then
        VMTEST_CONTRACT="$(vmtest_prebuilt_dir)/contract/contract_btrfs"
    else
        VMTEST_CONTRACT="$(cargo test -q --release -p rachi-snap --test contract_btrfs --no-run --message-format=json \
            | sed -n 's/.*"name":"contract_btrfs".*"executable":"\([^"]*\)".*/\1/p')"
    fi
    [ -x "$VMTEST_CONTRACT" ] || { echo "the contract test binary was not built: $VMTEST_CONTRACT" >&2; exit 1; }
}

# vmtest_installer_refused
# The installer of the working copy is not among the prebuilt programs.
vmtest_installer_refused() {
    if [ -n "${VMTEST_PREBUILT-}" ] && [ -n "${VMTEST_INSTALLER-}" ]; then
        echo "VMTEST_INSTALLER=1 builds rachi-install here; VMTEST_PREBUILT builds nothing" >&2
        exit 1
    fi
}

# vmtest_run <test file> <test binary arguments...>
# Runs the scenarios of crates/rachi-vmtest/tests/<test file>.rs.
vmtest_run() {
    local test="$1"
    shift
    if [ -n "${VMTEST_PREBUILT-}" ]; then
        local binary
        binary="$(vmtest_prebuilt_dir)/tests/$test"
        [ -x "$binary" ] || { echo "no test binary $binary: scripts/vmtest-prebuild.sh makes it" >&2; exit 1; }
        # As cargo runs it: from the directory of the crate.
        (cd crates/rachi-vmtest && exec "$binary" "$@")
    else
        cargo test -p rachi-vmtest --test "$test" -- "$@"
    fi
}

vmtest_prebuilt_dir() {
    [ -d "$VMTEST_PREBUILT" ] || { echo "VMTEST_PREBUILT=$VMTEST_PREBUILT is no directory: run scripts/vmtest-prebuild.sh first" >&2; exit 1; }
    realpath "$VMTEST_PREBUILT"
}
