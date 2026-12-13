#!/usr/bin/env bash
# Opens a shell in the development container with only this repository mounted.
# Build caches live in a named volume, so they survive between runs and never
# land in the repository.
#
#   DEV_SHELL_CACHE=<dir>  the cache is that host directory instead of the volume
#                          (CI keeps it between runs)
#   DEV_SHELL_SCCACHE=<dir> compiled crates are cached there by content (sccache), so a crate
#                          whose source is unchanged is taken, not compiled (CI keeps it between runs)
#   DEV_SHELL_NO_BUILD=1   use the image that is there, build it only if missing
#                          (CI loads it from its own cache)
set -euo pipefail

cd "$(dirname "$0")/.."
image="localhost/rachios-dev:latest"

if [ -z "${DEV_SHELL_NO_BUILD-}" ] || ! podman image exists "$image"; then
    podman build --quiet --tag "$image" scripts/dev-shell >/dev/null
fi
# A render node lets QEMU give a guest 3D graphics (virgl), which Wayland
# compositors in VM scenarios need. Passed in only where the host has one.
render_node=()
for node in /dev/dri/renderD*; do
    [ -c "$node" ] && [ -w "$node" ] && render_node+=(--device "$node")
done

sccache=()
if [ -n "${DEV_SHELL_SCCACHE-}" ]; then
    mkdir -p "$DEV_SHELL_SCCACHE"
    sccache=(--volume "$DEV_SHELL_SCCACHE":/sccache --env SCCACHE_DIR=/sccache
        --env SCCACHE_CACHE_SIZE=2G --env RUSTC_WRAPPER=sccache --env CARGO_INCREMENTAL=0)
fi

exec podman run --rm --interactive ${DEV_SHELL_TTY---tty} \
    --userns=keep-id \
    --security-opt label=disable \
    ${DEV_SHELL_KVM---device /dev/kvm} \
    "${render_node[@]}" \
    "${sccache[@]}" \
    ${DEV_SHELL_ARGS-} \
    --volume "$PWD":/work \
    --volume "${DEV_SHELL_CACHE:-rachios-dev-cache}":/cache \
    --env HOME=/cache/home \
    "$image" "$@"
