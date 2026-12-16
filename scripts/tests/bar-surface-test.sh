#!/usr/bin/env bash
# The bar surface of the shell on a real layer-shell: `Surfaces.bar` through the adapter of apps/rachi-shell
# (tests/bar-probe.qml) in a headless sway this script starts itself, with its own HOME and XDG_RUNTIME_DIR
# in a temporary directory. Two outputs; the bar must keep its zone free on each, at the top and at the
# bottom, and give it back when it goes. sway stands in for a compositor with layer-shell; the shell's own
# compositor is checked in the VM. Without sway or quickshell it prints a skip and exits 0; REQUIRE_QT=1
# turns the skip into a failure.
set -uo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
reserved=40
failures=0

for tool in sway swaymsg quickshell; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "bar-surface-test: $tool not found" >&2
        [ "${REQUIRE_QT:-0}" = 1 ] && exit 1
        echo "bar-surface-test: SKIPPED, nothing was tested" >&2
        exit 0
    fi
done

expect() {
    if [ "$2" = "$3" ]; then
        echo "ok   $1"
    else
        echo "FAIL $1: got '$2', expected '$3'"
        failures=$((failures + 1))
    fi
}

pause() {
    read -r -t "$1" _ < <(:) || true
}

run_edge() {
    local edge=$1 work sway_pid shell_pid sock display top
    work=$(mktemp -d)
    mkdir -m 700 "$work/run" "$work/home"
    printf 'output HEADLESS-1 resolution 1280x720\n' > "$work/config"
    local -a base=(env -i PATH="$PATH" HOME="$work/home" XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/home/.config"
        XDG_CACHE_HOME="$work/home/.cache" XDG_DATA_HOME="$work/home/.data" XDG_STATE_HOME="$work/home/.state" LANG=C.UTF-8)
    "${base[@]}" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman timeout 60 sway -c "$work/config" > "$work/sway.log" 2>&1 &
    sway_pid=$!
    for _ in $(seq 100); do
        find "$work/run" -name 'sway-ipc*' | grep -q . && break
        pause 0.1
    done
    sock=$(find "$work/run" -name 'sway-ipc*' | head -1)
    display=$(find "$work/run" -regex '.*/wayland-[0-9]+' -printf '%f\n' | head -1)
    rects() {
        env -i PATH="$PATH" SWAYSOCK="$sock" swaymsg -t get_workspaces -r | tr -d ' \n' | grep -o '"rect":{[^}]*}' | tr '\n' ' '
    }
    env -i PATH="$PATH" SWAYSOCK="$sock" swaymsg create_output > /dev/null
    pause 0.3
    expect "$edge: two outputs, whole before the bar" "$(rects)" \
        '"rect":{"x":0,"y":0,"width":1280,"height":720} "rect":{"x":1280,"y":0,"width":1920,"height":1080} '
    "${base[@]}" WAYLAND_DISPLAY="$display" QT_QPA_PLATFORM=wayland QT_QUICK_BACKEND=software QS_DISABLE_CRASH_HANDLER=1 \
        QML_IMPORT_PATH="$repo/apps/rachi-shell:$repo/qml" RACHI_BAR_EDGE="$edge" RACHI_BAR_RESERVED="$reserved" \
        timeout 30 quickshell -p "$repo/apps/rachi-shell/tests/bar-probe.qml" > "$work/shell.log" 2>&1 &
    shell_pid=$!
    for _ in $(seq 100); do
        [ "$(grep -c 'PROBE bar content' "$work/shell.log")" -ge 2 ] && break
        pause 0.1
    done
    pause 0.3
    expect "$edge: a bar was given on each output" "$(grep -c 'PROBE bar asked HEADLESS-[12] '"$edge $reserved"' true' "$work/shell.log")" 2
    expect "$edge: the content fills the surface on the first output" "$(grep -c "PROBE bar content 1280x$reserved" "$work/shell.log")" 1
    expect "$edge: the content fills the surface on the second output" "$(grep -c "PROBE bar content 1920x$reserved" "$work/shell.log")" 1
    top=0
    [ "$edge" = top ] && top=$reserved
    expect "$edge: the zone is kept free on each output" "$(rects)" \
        "\"rect\":{\"x\":0,\"y\":$top,\"width\":1280,\"height\":$((720 - reserved))} \"rect\":{\"x\":1280,\"y\":$top,\"width\":1920,\"height\":$((1080 - reserved))} "
    kill "$shell_pid" 2> /dev/null
    wait "$shell_pid" 2> /dev/null
    pause 0.3
    expect "$edge: the zone is given back when the bar goes" "$(rects)" \
        '"rect":{"x":0,"y":0,"width":1280,"height":720} "rect":{"x":1280,"y":0,"width":1920,"height":1080} '
    env -i PATH="$PATH" SWAYSOCK="$sock" swaymsg exit > /dev/null 2>&1
    kill "$sway_pid" 2> /dev/null
    wait "$sway_pid" 2> /dev/null
    rm -rf "$work"
}

run_edge top
run_edge bottom
echo "bar-surface-test: $failures failed"
[ "$failures" -eq 0 ]
