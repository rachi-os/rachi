#!/usr/bin/env bash
# The bar of the shell on a real layer-shell, in a headless sway this script starts itself with its own HOME
# and XDG_RUNTIME_DIR in a temporary directory; nothing of the session it is run from is in reach (no display,
# both D-Bus addresses and the PipeWire socket point into that directory).
#  1. apps/rachi-shell/tests/bar-shell-probe.qml: the bar as shell.qml places it, over fixed data. A bar on
#     each of two outputs with every module, the zone kept free; a bar for an output plugged in later, gone
#     with it; the settings (fixed, floating, bottom, s, l); one source or several taken away; the quiet bar;
#     an island opened and closed on its own surface with the zone unchanged (D-007), then the end island
#     and its sections by a pointer and a keyboard the script gives the compositor
#     (scripts/tests/virtual-input.py) with the window of a program below: a press opens, a press inside
#     changes nothing, a press on the window, Escape and a press on the bar close, a switch and a level ask
#     their source and leave the island as it is, a round button swaps the section, a press on another island
#     opens that one; and with the end island taken away, the round buttons of the centre lead to its
#     sections; the notifications (T63) through the centre: one on the face, three in a row, a low one,
#     one with actions and a critical one opening the centre into their card, the history of the bell island;
#     the bell island opening into the stack (`island`) and the cards under the bar (`cards`).
#  2. apps/rachi-shell/shell.qml itself, with a stand-in `rachi` that prints prepared answers: the bar on both
#     outputs where the settings say, with every real source out of reach, and no error of QML; a press on
#     the central island opens the controls there, because the end island has nothing to show.
# The theme is the base of qml/gallery/fixtures/theme, the texts are apps/rachi-shell/i18n. With
# RACHI_BAR_PICTURES=<dir> (and grim) a picture of each case is written there. sway stands in for a compositor
# with layer-shell; the shell's own compositor is checked in the VM. Without sway, quickshell or python3 it
# prints a skip and exits 0; REQUIRE_QT=1 turns the skip into a failure.
set -uo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
failures=0
pictures=${RACHI_BAR_PICTURES:-}

for tool in sway swaymsg quickshell python3; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "bar-shell-test: $tool not found" >&2
        [ "${REQUIRE_QT:-0}" = 1 ] && exit 1
        echo "bar-shell-test: SKIPPED, nothing was tested" >&2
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

# The pipe is opened for writing too, so the read sees no end of it and waits its time out.
pause() {
    read -r -t "$1" _ <> <(:) || true
}

# until <tries> <command...>: the command is tried every 0.1 s until it holds.
until_holds() {
    local tries=$1
    shift
    for _ in $(seq "$tries"); do
        "$@" && return 0
        pause 0.1
    done
    return 1
}

work=$(mktemp -d)
sway_pid=
shell_pid=
input_pid=
finish() {
    [ -n "$input_pid" ] && kill "$input_pid" 2> /dev/null
    [ -n "$shell_pid" ] && kill "$shell_pid" 2> /dev/null
    [ -n "$sway_pid" ] && kill "$sway_pid" 2> /dev/null
    wait 2> /dev/null
    rm -rf "$work"
}
trap finish EXIT

mkdir -m 700 "$work/run" "$work/home"
mkdir "$work/bin"
# shellcheck source=scripts/lib/isolate.sh
. "$repo/scripts/lib/isolate.sh"
isolated_env "$work/home"
base=("${isolated[@]}" XDG_RUNTIME_DIR="$work/run" LANG=C.UTF-8)

# The answers of `rachi theme show`, `rachi i18n show` and `rachi bar show`, in the shape the hosts read.
python3 -I - "$repo" "$work" << 'PYTHON'
import json
import re
import sys

repo, work = sys.argv[1], sys.argv[2]


def flatten(prefix, node, found):
    for name, value in node.items():
        path = name if prefix == "" else prefix + "." + name
        found[path] = value
        if isinstance(value, dict):
            flatten(path, value, found)
    return found


with open(repo + "/qml/gallery/fixtures/theme/Theme-dark.json", encoding="utf-8") as file:
    theme = json.load(file)
theme["ui"]["effects"] = "none"
with open(work + "/theme.json", "w", encoding="utf-8") as file:
    json.dump({"theme": flatten("", theme, {}), "watch": [], "pending": False}, file)
with open(repo + "/qml/gallery/fixtures/theme/Theme-light.json", encoding="utf-8") as file:
    theme = json.load(file)
theme["ui"]["effects"] = "none"
with open(work + "/theme-light.json", "w", encoding="utf-8") as file:
    json.dump({"theme": flatten("", theme, {}), "watch": [], "pending": False}, file)
for language in ("en", "ru"):
    messages = {}
    with open(repo + "/apps/rachi-shell/i18n/" + language + "/shell.ftl", encoding="utf-8") as file:
        for line in file:
            found = re.match(r"^([a-z0-9-]+) = (.+)$", line.rstrip("\n"))
            if found:
                messages[found.group(1)] = found.group(2)
    answer = {"lang": language, "messages": messages, "plurals": {}, "watch": [], "pending": False, "problems": []}
    with open(work + "/i18n-" + language + ".json", "w", encoding="utf-8") as file:
        json.dump(answer, file, ensure_ascii=False)
look = {"preset": "floating", "position": "bottom", "size": "m"}
bar = {"resolved": {"look": look, "lanes": {}, "warnings": []}, "sources": {"desktop": None, "layout": None, "agents": None, "notify": None}}
with open(work + "/bar.json", "w", encoding="utf-8") as file:
    json.dump(bar, file)
PYTHON

printf 'output HEADLESS-1 resolution 1280x720\n' > "$work/config"
"${base[@]}" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman timeout 180 sway -c "$work/config" > "$work/sway.log" 2>&1 &
sway_pid=$!
until_holds 100 sh -c "find '$work/run' -name 'sway-ipc*' | grep -q ."
sock=$(find "$work/run" -name 'sway-ipc*' | head -1)
display=$(find "$work/run" -regex '.*/wayland-[0-9]+' -printf '%f\n' | head -1)

msg() {
    env -i PATH="$PATH" SWAYSOCK="$sock" swaymsg "$@"
}

rects() {
    msg -t get_workspaces -r | tr -d ' \n' | grep -o '"rect":{[^}]*}' | tr '\n' ' '
}

rects_are() {
    [ "$(rects)" = "$1" ]
}

picture() {
    [ -n "$pictures" ] && command -v grim > /dev/null 2>&1 || return 0
    mkdir -p "$pictures"
    "${base[@]}" WAYLAND_DISPLAY="$display" grim -o "$2" "$pictures/$1.png" 2> /dev/null || echo "bar-shell-test: no picture of $1" >&2
}

start_shell() {
    local config=$1
    shift
    : > "$work/shell.log"
    "${base[@]}" PATH="$work/bin:$PATH" WAYLAND_DISPLAY="$display" QT_QPA_PLATFORM=wayland QT_QUICK_BACKEND=software QS_DISABLE_CRASH_HANDLER=1 \
        QML_IMPORT_PATH="$repo/apps/rachi-shell:$repo/qml" RACHI_PROBE_THEME="$work/theme.json" "$@" \
        timeout 60 quickshell --no-color -p "$config" > "$work/shell.log" 2>&1 &
    shell_pid=$!
}

# The virtual pointer and keyboard of scripts/tests/virtual-input.py, kept while a scenario presses: a seat
# that loses its keyboard takes the focus from every surface.
start_input() {
    rm -f "$work/to-input" "$work/from-input"
    mkfifo "$work/to-input" "$work/from-input"
    "${base[@]}" WAYLAND_DISPLAY="$display" python3 -I "$repo/scripts/tests/virtual-input.py" 3200 1080 < "$work/to-input" > "$work/from-input" &
    input_pid=$!
    exec {input_to}> "$work/to-input" {input_from}< "$work/from-input"
    read -r -t 10 _ <&"$input_from" || echo "bar-shell-test: no virtual input" >&2
}

stop_input() {
    exec {input_to}>&- {input_from}<&-
    wait "$input_pid" 2> /dev/null
    input_pid=
}

stop_shell() {
    kill "$shell_pid" 2> /dev/null
    wait "$shell_pid" 2> /dev/null
    shell_pid=
    until_holds 50 rects_are "$whole" || true
}

bars() {
    grep -c "PROBE bar $1" "$work/shell.log"
}

last_bar() {
    grep "PROBE bar $1 " "$work/shell.log" | tail -1 | sed 's/.*PROBE bar //'
}

# The errors of QML in the log of the shell, on one line; nothing when there is none.
qml_errors() {
    grep -E 'TypeError|ReferenceError|is not a type|is not installed|Cannot assign|Unable to assign|failed to load|Binding loop' "$work/shell.log" | tr '\n' ' '
}

msg create_output > /dev/null
whole='"rect":{"x":0,"y":0,"width":1280,"height":720} "rect":{"x":1280,"y":0,"width":1920,"height":1080} '
until_holds 50 rects_are "$whole"
expect "two outputs, whole before the bar" "$(rects)" "$whole"

everything='workspaces agentsUsage agentsReset media clock date bars microphone layout network volume battery'

# probe_case <name> <edge> <reserved> <band height> <modules> [VARIABLE=value ...]
probe_case() {
    local name=$1 edge=$2 reserved=$3 modules=$4 top=0 kept
    shift 4
    start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" "$@"
    [ "$edge" = top ] && top=$reserved
    kept="\"rect\":{\"x\":0,\"y\":$top,\"width\":1280,\"height\":$((720 - reserved))} \"rect\":{\"x\":1280,\"y\":$top,\"width\":1920,\"height\":$((1080 - reserved))} "
    until_holds 100 rects_are "$kept"
    pause 0.3
    expect "$name: the zone is kept free on each output" "$(rects)" "$kept"
    expect "$name: the bar of the first output" "$(last_bar HEADLESS-1)" "HEADLESS-1 $edge $reserved 1280x$reserved $modules"
    expect "$name: the bar of the second output" "$(last_bar HEADLESS-2)" "HEADLESS-2 $edge $reserved 1920x$reserved $modules"
    expect "$name: no error of QML" "$(qml_errors)" ""
    picture "$name" HEADLESS-1
}

probe_case islands top 40 "$everything"

# An output plugged in while the shell runs gets its bar; unplugged, the bar goes and the others stay.
msg create_output > /dev/null
until_holds 100 sh -c "grep -q 'PROBE bar HEADLESS-3 ' '$work/shell.log'"
pause 0.3
expect "a third output gets its bar" "$(last_bar HEADLESS-3 | cut -d' ' -f1-3)" "HEADLESS-3 top 40"
expect "the zone is kept free on the third output" "$(rects | grep -c '"y":40,"width":1920,"height":1040} "rect":{"x":3200,"y":40')" 1
msg output HEADLESS-3 unplug > /dev/null
until_holds 100 sh -c "grep -q 'PROBE gone HEADLESS-3' '$work/shell.log'"
pause 0.3
expect "the bar goes with its output" "$(grep -c 'PROBE gone HEADLESS-3' "$work/shell.log")" 1
expect "the other bars stay" "$(rects)" '"rect":{"x":0,"y":40,"width":1280,"height":680} "rect":{"x":1280,"y":40,"width":1920,"height":1040} '
expect "the shell runs on" "$(kill -0 "$shell_pid" 2> /dev/null && echo yes)" yes
expect "no error of QML after the outputs moved" "$(qml_errors)" ""
stop_shell
expect "the zone is given back when the bar goes" "$(rects)" "$whole"

probe_case fixed top 32 "$everything" RACHI_PROBE_PRESET=fixed
stop_shell
probe_case floating-bottom bottom 40 "$everything" RACHI_PROBE_PRESET=floating RACHI_PROBE_POSITION=bottom
stop_shell
probe_case islands-s top 36 "$everything" RACHI_PROBE_SIZE=s
stop_shell
probe_case islands-l-bottom bottom 48 "$everything" RACHI_PROBE_SIZE=l RACHI_PROBE_POSITION=bottom
stop_shell
# What `rachi bar module` arranged (M9 T85): the modules of each island in the order of their lane, the
# layout indicator and the date taken off; the islands keep their modules and close up.
turned_lanes='{"start":["workspaces","agentsReset","agentsUsage"],"center":["clock","media","timer","bars"],"end":["battery","volume","network","microphone"]}'
probe_case islands-turned top 40 'workspaces agentsReset agentsUsage clock media bars battery volume network microphone' RACHI_PROBE_LANES="$turned_lanes"
stop_shell
probe_case fixed-turned top 32 'workspaces agentsReset agentsUsage clock media bars battery volume network microphone' RACHI_PROBE_PRESET=fixed RACHI_PROBE_LANES="$turned_lanes"
stop_shell
probe_case one-turned top 40 'workspaces clock media bars battery volume network microphone' RACHI_PROBE_ISLANDS=one RACHI_PROBE_LANES="$turned_lanes"
stop_shell
probe_case quiet top 40 'workspaces agentsUsage agentsReset clock date layout network volume battery' RACHI_PROBE_QUIET=1
stop_shell
probe_case no-battery top 40 'workspaces agentsUsage agentsReset media clock date bars microphone layout network volume' RACHI_PROBE_BREAK=battery
stop_shell
probe_case only-the-clock top 40 'clock date' RACHI_PROBE_BREAK=desktop,agents,media,microphone,layout,network,volume,battery
stop_shell
probe_case no-source-at-all top 40 '' RACHI_PROBE_BREAK=desktop,clock,agents,media,microphone,layout,network,volume,battery,notify
stop_shell

# D-007: an island opens on its own surface over the windows and closes again; the zone the bar keeps free
# is the same before, while and after, and nothing of the island exists at rest.
start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_OPEN=1
kept='"rect":{"x":0,"y":40,"width":1280,"height":680} "rect":{"x":1280,"y":40,"width":1920,"height":1040} '
until_holds 100 rects_are "$kept"
expect "island: at rest the zone is kept and no island surface exists" "$(rects) $(grep -c 'PROBE island .* open' "$work/shell.log")" "$kept 0"
until_holds 100 sh -c "[ \"\$(grep -c 'PROBE island HEADLESS-[12] open' '$work/shell.log')\" -ge 2 ]"
expect "island: the centre of the first output opens 560 wide in its place" "$(grep 'PROBE island HEADLESS-1 open' "$work/shell.log" | tail -1 | sed 's/.*PROBE island //')" "HEADLESS-1 open 560x190 at 360,8"
expect "island: and of the second output, on its own surface" "$(grep 'PROBE island HEADLESS-2 open' "$work/shell.log" | tail -1 | sed 's/.*PROBE island //')" "HEADLESS-2 open 560x190 at 680,8"
expect "island: the zone does not change while an island is open" "$(rects)" "$kept"
picture island-open HEADLESS-1
# Each output says `closed` once at the start and once more when its island has closed.
until_holds 100 sh -c "[ \"\$(grep -c 'PROBE island HEADLESS-[12] closed' '$work/shell.log')\" -ge 4 ]"
pause 0.3
expect "island: both closed again" "$(grep -c 'PROBE island HEADLESS-[12] closed' "$work/shell.log") $(grep 'PROBE island' "$work/shell.log" | tail -2 | sed 's/.*PROBE island HEADLESS-[12] //' | tr '\n' ' ')" "4 closed closed "
expect "island: the zone is the same after" "$(rects)" "$kept"
expect "island: every press was taken" "$(grep 'PROBE press' "$work/shell.log" | sed 's/.*PROBE press HEADLESS-[0-9] //' | sort -u | tr '\n' ' ')" "true "
expect "island: no error of QML" "$(qml_errors)" ""
stop_shell

# The same by a pointer and a keyboard of the compositor, on the real surfaces, with the window of a program
# below, on the end island and its real sections over the fixed data. A press on the closed island opens
# "controls" in its place and a press inside gives its surface the keyboard and changes nothing; a press on
# the window goes past the island's surface (its input region is the island and its round buttons only), the
# window takes the keyboard and the island closes; Escape closes; a press on the bar beside it closes. A
# press on a switch or a level asks its source and leaves the island as it is; the round button of "sound"
# swaps the section in place; a press on another island opens that one.
start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_OPEN=pointer
until_holds 100 rects_are "$kept"
start_input
act() {
    echo "$*" >&"$input_to"
    read -r -t 10 _ <&"$input_from" || echo "bar-shell-test: no answer to $*" >&2
}
island_lines() {
    grep -c "PROBE island HEADLESS-1 $1" "$work/shell.log"
}
island_last() {
    grep "PROBE $1" "$work/shell.log" | tail -1 | sed 's/.*PROBE //'
}
# until_lines <kind> <count>: waits until the island of the first output has said `kind` that many times.
until_lines() {
    until_holds 50 sh -c "[ \"\$(grep -c 'PROBE island HEADLESS-1 $1' '$work/shell.log')\" -ge $2 ]"
}
asked() {
    grep 'PROBE asked' "$work/shell.log" | sed 's/.*PROBE asked //' | tr '\n' ',' 
}
controls='island HEADLESS-1 open 400x166 at 872,8'
pause 0.5
act press 46 24
pause 0.3
expect "pointer: a workspace keeps its press" "$(grep -c 'PROBE focus 2' "$work/shell.log")" 1
act press 1100 24
until_lines open 1
expect "pointer: a press on the end island opens the controls in its place" "$(island_last 'island HEADLESS-1')" "$controls"
act press 960 30
pause 0.5
expect "pointer: a press inside the open island leaves it open" "$(island_lines open) $(island_lines closed)" "1 1"
expect "pointer: its surface has the keyboard" "$(island_last 'focus HEADLESS-1')" "focus HEADLESS-1 true"
picture island-controls HEADLESS-1
act press 200 500
until_lines closed 2
expect "pointer: a press on the window beside it closes it" "$(island_lines closed) $(island_last 'focus HEADLESS-1')" "2 focus HEADLESS-1 false"
act press 1100 24
until_lines open 2
act press 960 30
pause 0.3
act escape
until_lines closed 3
expect "pointer: Escape closes it" "$(island_lines closed)" 3
act press 1100 24
until_lines open 3
act press 450 24
until_lines closed 4
expect "pointer: a press on the bar beside it closes it" "$(island_lines closed)" 4
# The controls: Wi-Fi is the first switch, Bluetooth the second, do not disturb the third, the volume the
# level under them; the
# presses on the levels land on the middle of their tracks.
act press 1100 24
until_lines open 4
act press 937 76
act press 1019 76
act press 1101 76
act press 1060 142
pause 0.5
expect "pointer: a switch and a level ask their sources" "$(asked)" "wifi false,bluetooth true,dnd true,volume 50,"
expect "pointer: and the island stays as it was" "$(island_lines open) $(island_lines closed) $(island_last 'island HEADLESS-1')" "4 4 $controls"
picture island-controls-changed HEADLESS-1
# The round buttons stand before the island: the second one is the sound of programs.
act press 838 128
until_holds 50 sh -c "grep -q 'PROBE island HEADLESS-1 open 400x162' '$work/shell.log'"
expect "pointer: a round button swaps the section in place" "$(island_lines closed) $(island_last 'island HEADLESS-1')" "4 island HEADLESS-1 open 400x162 at 872,8"
act press 1091 103
pause 0.5
expect "pointer: the level of a program asks its stream" "$(asked)" "wifi false,bluetooth true,dnd true,volume 50,Browser 50,"
picture island-sound HEADLESS-1
act press 838 74
until_holds 50 sh -c "[ \"\$(grep -c 'PROBE island HEADLESS-1 open 400x166' '$work/shell.log')\" -ge 5 ]"
expect "pointer: and back to the controls" "$(island_last 'island HEADLESS-1')" "$controls"
act press 640 24
until_holds 50 sh -c "grep -q 'PROBE island HEADLESS-1 open 560x' '$work/shell.log'"
expect "pointer: a press on another island opens that one in its place" "$(island_last 'island HEADLESS-1')" "island HEADLESS-1 open 560x190 at 360,8"
# The agents island is the home of the section "agents" (D-007): the limits of the account in use as cards,
# the other account as a row.
act press 300 24
until_holds 50 sh -c "grep -q 'PROBE section HEADLESS-1 agents' '$work/shell.log'"
until_holds 50 sh -c "grep 'PROBE island HEADLESS-1' '$work/shell.log' | tail -1 | grep -q 'open 400x'"
pause 0.3
expect "pointer: a press on the agents island opens the agents in its place" "$(grep 'PROBE section HEADLESS-1' "$work/shell.log" | tail -1 | sed 's/.*HEADLESS-1 //') $(island_last 'island HEADLESS-1')" "agents island HEADLESS-1 open 400x245 at 200,8"
picture island-agents HEADLESS-1
act escape
pause 0.5
expect "pointer: the zone is the same" "$(rects)" "$kept"
expect "pointer: no error of QML" "$(qml_errors)" ""
stop_input
stop_shell

# The agents once more over the light theme: the island is black there too.
start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_OPEN=pointer \
    RACHI_PROBE_THEME="$work/theme-light.json" RACHI_PROBE_WINDOW="#e8e8e8"
until_holds 100 rects_are "$kept"
start_input
pause 0.5
act press 300 24
until_lines open 1
pause 0.3
expect "light: the agents open the same" "$(island_last 'section HEADLESS-1') $(island_last 'island HEADLESS-1')" "section HEADLESS-1 agents island HEADLESS-1 open 400x245 at 152,8"
expect "light: no error of QML" "$(qml_errors)" ""
picture island-agents-light HEADLESS-1
stop_input
stop_shell

# Where the pointer presses: the bell island; the first action of the card the centre opens into, and its
# close button (the mockup of 2026-12-18 laid out with the base theme).
bell="172 24"
alert_height=148
first_action="463 116"
urgent_close="875 72"
stack_height=264
# Notifications (T63), through the centre (the default of `bar.notifications`): one notification takes the
# face of the central island for 4 s; three in a row come one after another; one with actions opens the
# centre into its card, whose first action is pressed there; a critical one opens it under do not disturb and
# stays; a low one only counts; the bell island opens the history. The zone of the bar never changes.
notice_start() {
    start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_OPEN=pointer "$@"
    until_holds 100 rects_are "$kept"
    start_input
}
notice_stop() {
    expect "$1: the zone is the same" "$(rects)" "$kept"
    expect "$1: no error of QML" "$(qml_errors)" ""
    stop_input
    stop_shell
}
faces() {
    grep 'PROBE event HEADLESS-1 notification' "$work/shell.log" | sed 's/.*HEADLESS-1 //' | tr '\n' ' '
}
notice_start RACHI_PROBE_NOTICE=one
until_holds 50 sh -c "grep -q 'PROBE event HEADLESS-1 notification-1' '$work/shell.log'"
pause 0.3
expect "notice: one takes the face of the centre" "$(island_last 'event-face HEADLESS-1')" "event-face HEADLESS-1 bell|Anna|At seven, bring bread and milk from the shop by the station"
expect "notice: on both outputs" "$(grep -c 'PROBE event HEADLESS-2 notification-1' "$work/shell.log")" 1
picture notice-one HEADLESS-1
until_holds 60 sh -c "grep 'PROBE event HEADLESS-1' '$work/shell.log' | tail -1 | grep -q none"
expect "notice: and gives it back after its time" "$(grep 'PROBE event HEADLESS-1' "$work/shell.log" | tail -1 | sed 's/.*HEADLESS-1 //')" "none"
expect "notice: no island opened for it" "$(island_lines open)" 0
notice_stop notice

notice_start RACHI_PROBE_NOTICE=three
until_holds 150 sh -c "grep 'PROBE event HEADLESS-1' '$work/shell.log' | tail -1 | grep -q none && grep -q 'notification-3' '$work/shell.log'"
expect "three: one after another, none dropped" "$(faces)" "notification-1 notification-2 notification-3 "
notice_stop three

notice_start RACHI_PROBE_NOTICE=low
until_holds 50 sh -c "grep -q 'PROBE notice 1 low' '$work/shell.log'"
pause 1
expect "low: it does not pop" "$(grep 'PROBE notice' "$work/shell.log" | sed 's/.*PROBE //') $(faces)$(island_lines open)" "notice 1 low pops false 0"
picture notice-low HEADLESS-1
notice_stop low

notice_start RACHI_PROBE_NOTICE=actions
until_lines open 1
pause 0.3
expect "actions: the centre opens into the card" "$(island_last 'section HEADLESS-1') $(island_last 'island HEADLESS-1' | cut -d' ' -f3-4)" "section HEADLESS-1 alert open 560x$alert_height"
expect "actions: not on the face" "$(faces)" ""
picture notice-actions HEADLESS-1
act press "$first_action"
until_lines closed 2
expect "actions: its first action is asked and the centre closes" "$(asked)" "invoke 1 install,"
notice_stop actions

notice_start RACHI_PROBE_NOTICE=urgent
until_lines open 1
pause 0.3
picture notice-urgent HEADLESS-1
pause 7
expect "urgent: under do not disturb it opens the centre and stays" "$(island_last 'section HEADLESS-1') $(island_lines open) $(island_lines closed)" "section HEADLESS-1 alert 1 1"
act press "$urgent_close"
until_lines closed 2
expect "urgent: the close button dismisses it" "$(asked)" "dismiss 1,"
notice_stop urgent

for scheme in dark light; do
    theme_file="$work/theme.json"
    [ "$scheme" = light ] && theme_file="$work/theme-light.json"
    notice_start RACHI_PROBE_NOTICE=history RACHI_PROBE_THEME="$theme_file" RACHI_PROBE_WINDOW="$([ "$scheme" = light ] && echo '#e8e8e8' || echo '#404040')"
    until_holds 50 sh -c "grep -q 'PROBE notice 6' '$work/shell.log'"
    pause 0.5
    act press "$bell"
    until_holds 50 sh -c "grep -q 'PROBE section HEADLESS-1 notifications' '$work/shell.log'"
    pause 0.5
    expect "history ($scheme): the bell island opens the history" "$(island_last 'section HEADLESS-1') $(island_last 'island HEADLESS-1' | cut -d' ' -f3)" "section HEADLESS-1 notifications open"
    picture "notice-history-$scheme" HEADLESS-1
    notice_stop "history ($scheme)"
done
notice_start RACHI_PROBE_NOTICE=urgent RACHI_PROBE_THEME="$work/theme-light.json" RACHI_PROBE_WINDOW="#e8e8e8"
until_lines open 1
pause 0.3
picture notice-urgent-light HEADLESS-1
notice_stop "urgent (light)"
notice_start RACHI_PROBE_NOTICE=actions RACHI_PROBE_THEME="$work/theme-light.json" RACHI_PROBE_WINDOW="#e8e8e8"
until_lines open 1
pause 0.3
picture notice-actions-light HEADLESS-1
notice_stop "actions (light)"

# The other two placements of `bar.notifications`. `island`: the notifications island opens into the stack
# of what popped and goes back to the bell after its time; nothing on the face of the centre. `cards`: black
# cards under the bar at the end side on a surface of their own, gone after their time.
notice_start RACHI_PROBE_NOTICE=three RACHI_PROBE_NOTIFICATIONS=island
until_lines open 1
until_holds 50 sh -c "grep -q 'PROBE toasts 1,2,3 more 0' '$work/shell.log'"
pause 0.5
expect "island placement: the bell island opens into the stack" "$(island_last 'section HEADLESS-1') $(island_last 'island HEADLESS-1' | cut -d' ' -f3-6)" "section HEADLESS-1 toasts open 400x$stack_height at 152,8"
expect "island placement: nothing on the face" "$(faces)" ""
picture notice-island HEADLESS-1
until_lines closed 2
expect "island placement: back to the bell after its time" "$(island_lines open) $(island_lines closed)" "1 2"
notice_stop "island placement"

notice_start RACHI_PROBE_NOTICE=three RACHI_PROBE_NOTIFICATIONS=cards
until_holds 50 sh -c "grep -q 'notifications: cards on HEADLESS-1' '$work/shell.log'"
pause 0.8
expect "cards: three cards under the bar, no island and nothing on the face" "$(grep 'PROBE toasts' "$work/shell.log" | tail -1 | sed 's/.*PROBE //') $(island_lines open) $(faces)" "toasts 1,2,3 more 0 0 "
picture notice-cards HEADLESS-1
until_holds 80 sh -c "grep 'PROBE toasts' '$work/shell.log' | tail -1 | grep -q 'toasts  more 0'"
expect "cards: gone after their time" "$(grep 'PROBE toasts' "$work/shell.log" | tail -1 | sed 's/.*PROBE //')" "toasts  more 0"
notice_stop cards

notice_start RACHI_PROBE_NOTICE=urgent RACHI_PROBE_NOTIFICATIONS=cards
until_holds 50 sh -c "grep -q 'notifications: cards on HEADLESS-1' '$work/shell.log'"
pause 0.8
picture notice-cards-urgent HEADLESS-1
notice_stop "cards (urgent)"

# The section "system" is the third of the end island (05.12). Its readings come from `rachi sys watch`, which
# the real source of the shell runs only while the section is open: no such process before the island opens,
# none while another section of the island shows, one while "system" shows, none after a swap to another
# section, after the island closes and after the shell ends. `rachi` is a command of this test that prints
# one fixed line five times a second while somebody reads it; only its processes are counted, by its path.
cat > "$work/bin/rachi" << 'RACHI'
#!/bin/sh
[ "$1 $2" = "sys watch" ] || exit 2
while echo '{"load":12.4,"memory":{"used":10093173760,"total":34359738368},"temperature":47.3,"network":{"down":2000000,"up":202010}}'; do
    sleep 0.2
done
RACHI
chmod +x "$work/bin/rachi"
watching() {
    pgrep -f "^/bin/sh $work/bin/rachi sys watch" | wc -l
}
watching_is() {
    [ "$(watching)" = "$1" ]
}
system_said() {
    grep 'PROBE system' "$work/shell.log" | sed 's/.*PROBE system //' | tr '\n' ' '
}
system_case() {
    local name=$1
    shift
    start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_OPEN=pointer "$@"
    until_holds 100 rects_are "$kept"
    start_input
    pause 0.5
    expect "$name: nothing reads the machine before the island opens" "$(watching)" 0
    act press 1100 24
    until_lines open 1
    pause 0.3
    expect "$name: nor while the controls show" "$(island_last 'section HEADLESS-1') $(watching)" "section HEADLESS-1 controls 0"
    act press 838 182
    until_holds 50 sh -c "grep -q 'PROBE section HEADLESS-1 system' '$work/shell.log'"
    until_holds 50 sh -c "grep -q 'PROBE system known' '$work/shell.log'"
    pause 0.5
    expect "$name: the third round button opens the system in place" "$(island_last 'section HEADLESS-1') $(island_last 'island HEADLESS-1')" "section HEADLESS-1 system island HEADLESS-1 open 400x198 at 872,8"
    expect "$name: one command reads the machine while it shows" "$(watching)" 1
    expect "$name: and its line is what the source holds" "$(system_said)" "known 12.4 10093173760 47.3 2202010 "
    picture "$name" HEADLESS-1
    act press 838 74
    until_holds 50 sh -c "grep 'PROBE section HEADLESS-1' '$work/shell.log' | tail -1 | grep -q controls"
    until_holds 30 watching_is 0
    expect "$name: a swap to another section stops the command" "$(watching) $(system_said | awk '{ print $NF }')" "0 forgotten"
    act press 838 182
    until_holds 50 watching_is 1
    expect "$name: opened again it runs again" "$(watching)" 1
    act press 450 24
    until_lines closed 2
    until_holds 30 watching_is 0
    expect "$name: a closed island leaves no command" "$(watching)" 0
    act press 1100 24
    until_lines open 2
    act press 838 182
    until_holds 50 watching_is 1
    expect "$name: no error of QML" "$(qml_errors)" ""
    stop_input
    stop_shell
    until_holds 30 watching_is 0
    expect "$name: a shell that ends with the section open leaves none either" "$(watching)" 0
}
system_case island-system
system_case island-system-light RACHI_PROBE_THEME="$work/theme-light.json" RACHI_PROBE_WINDOW="#e8e8e8"

# The end island with nothing to show is not on the bar, and the centre holds its sections (D-007): a press on
# the central island opens its own section, and its round buttons, in a column at its start side, lead to
# the controls, to the sound of programs and to the system, then to its own, each in place.
start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_OPEN=pointer \
    RACHI_PROBE_BREAK=microphone,layout,network,volume,battery
until_holds 100 sh -c "[ \"\$(grep -c 'PROBE bar HEADLESS-[12] ' '$work/shell.log')\" -ge 2 ]"
start_input
section_last() {
    grep 'PROBE section HEADLESS-1' "$work/shell.log" | tail -1 | sed 's/.*HEADLESS-1 //'
}
until_section() {
    until_holds 50 sh -c "grep 'PROBE section HEADLESS-1' '$work/shell.log' | tail -1 | grep -q ' $1\$'"
}
pause 0.5
act press 640 24
until_lines open 1
expect "centre: a press opens its own section" "$(section_last) $(island_last 'island HEADLESS-1')" "music island HEADLESS-1 open 560x190 at 360,8"
act press 326 74
until_section controls
pause 0.3
expect "centre: the first round button leads to the controls of the absent island" "$(section_last) $(island_lines closed)" "controls 1"
picture island-centre-controls HEADLESS-1
act press 326 128
until_section volume
pause 0.3
expect "centre: the second one to the sound of programs, in place" "$(section_last) $(island_lines closed) $(island_last 'island HEADLESS-1' | sed 's/open [0-9x]* //')" "volume 1 island HEADLESS-1 at 360,8"
picture island-centre-volume HEADLESS-1
act press 326 182
until_section system
until_holds 50 watching_is 1
pause 0.3
expect "centre: the third to the system, and its command runs here too" "$(section_last) $(island_lines closed) $(watching)" "system 1 1"
picture island-centre-system HEADLESS-1
act press 326 236
until_section notifications
pause 0.3
expect "centre: the bell is quiet, so the history is a round button here" "$(section_last) $(island_lines closed)" "notifications 1"
act press 326 290
until_section timer
until_holds 30 watching_is 0
pause 0.3
expect "centre: its own timer stands below them in the column, and the command is gone" "$(section_last) $(island_lines closed) $(watching)" "timer 1 0"
picture island-timer HEADLESS-1
# The button of music stands under the middle of the island, whatever its height is now.
under() {
    island_last 'island HEADLESS-1' | sed 's/.*open [0-9]*x\([0-9]*\) at.*/\1/' | awk '{ print $1 + 8 + 12 + 22 }'
}
act press 640 "$(under)"
until_section music
pause 0.3
expect "centre: and music under the island" "$(section_last) $(island_lines closed) $(island_last 'island HEADLESS-1')" "music 1 island HEADLESS-1 open 560x190 at 360,8"
act press 640 160
pause 0.5
expect "centre: the button in the middle asks the player to pause" "$(asked)" "media pause,"
picture island-music-paused HEADLESS-1
# The timer is started in its section and goes on with the island closed: the resting face of the centre
# shows what is left, and no longer what played.
act press 326 290
until_section timer
pause 0.3
act press 866 67
pause 0.5
expect "centre: Start starts the timer of the shell, the island stays" "$(asked) $(island_lines closed)" "media pause,timer start, 1"
picture island-timer-running HEADLESS-1
act escape
until_lines closed 2
pause 0.3
expect "centre: closed, its face shows the time left" "$(last_bar HEADLESS-1)" "HEADLESS-1 top 40 1280x40 workspaces agentsUsage agentsReset clock date timer"
picture island-centre-timer-face HEADLESS-1
until_holds 50 sh -c "grep -q 'PROBE timer 14:5' '$work/shell.log'"
expect "centre: and the time goes on" "$(grep -c 'PROBE timer 14:59' "$work/shell.log")" 1
expect "centre: no error of QML" "$(qml_errors)" ""
stop_input
stop_shell

# The setting "one central island" (D-007, `bar.islands = "one"`): the bar is one capsule in the middle with
# nothing at the sides, and the zone it reserves is the same. A press where a side island stood opens nothing.
# A press on the island opens its own section; its own timer is at its start side, music under it, and the
# sections that have a home elsewhere in a column at its end side: controls, sound, agents, system. Each is
# reached in place, without the island closing. Over the dark and the light theme.
one_case() {
    local name=$1
    shift
    start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_OPEN=pointer \
        RACHI_PROBE_ISLANDS=one "$@"
    until_holds 100 rects_are "$kept"
    until_holds 100 sh -c "[ \"\$(grep -c 'PROBE bar HEADLESS-[12] ' '$work/shell.log')\" -ge 2 ]"
    start_input
    pause 0.5
    expect "$name: the zone is the one of the small islands" "$(rects)" "$kept"
    expect "$name: one island holds the workspaces, the centre and the state" "$(last_bar HEADLESS-1)" \
        "HEADLESS-1 top 40 1280x40 workspaces media clock date bars microphone layout network volume battery"
    expect "$name: the centre is the only island that opens" "$(grep 'PROBE homes HEADLESS-1' "$work/shell.log" | tail -1 | sed 's/.*HEADLESS-1 //')" "center"
    picture "$name" HEADLESS-1
    act press 1100 24
    act press 300 24
    pause 0.5
    expect "$name: a press where a side island stood opens nothing" "$(island_lines open) $(grep -c 'island: a press on the bar of HEADLESS-1' "$work/shell.log")" "0 2"
    act press 640 24
    until_lines open 1
    expect "$name: a press on the island opens its own section" "$(section_last) $(island_last 'island HEADLESS-1')" "music island HEADLESS-1 open 560x190 at 359,8"
    picture "$name-open" HEADLESS-1
    act press 954 74
    until_section controls
    act press 954 128
    until_section volume
    act press 954 182
    until_section agents
    act press 954 236
    until_section system
    until_holds 50 watching_is 1
    pause 0.3
    expect "$name: the column at its end side leads to the sections of the islands that are not there" \
        "$(grep 'PROBE section HEADLESS-1' "$work/shell.log" | sed 's/.*HEADLESS-1 //' | tr '\n' ' ')$(watching)" "music controls volume agents system 1"
    picture "$name-system" HEADLESS-1
    act press 326 74
    until_section timer
    until_holds 30 watching_is 0
    act press 640 "$(under)"
    until_section music
    pause 0.3
    expect "$name: its own timer at its start side and music under it" \
        "$(grep 'PROBE section HEADLESS-1' "$work/shell.log" | tail -2 | sed 's/.*HEADLESS-1 //' | tr '\n' ' ')$(watching)" "timer music 0"
    expect "$name: every section in place, the island never closed" "$(island_lines closed) $(island_last 'island HEADLESS-1')" "1 island HEADLESS-1 open 560x190 at 359,8"
    act press 640 40
    act escape
    until_lines closed 2
    expect "$name: Escape closes it and the zone is unchanged" "$(island_lines closed) $(rects)" "2 $kept"
    expect "$name: no error of QML" "$(qml_errors)" ""
    stop_input
    stop_shell
}
one_case island-one
one_case island-one-light RACHI_PROBE_THEME="$work/theme-light.json" RACHI_PROBE_WINDOW="#e8e8e8"

# The events of the central island (D-007): the probe changes the volume and plugs the charger in at the same
# moment (`RACHI_PROBE_EVENT`). One event at a time on the face of the centre, in the order they came, each
# for its time, then the face is back; the zone and the other islands are what they were. Once more over the
# light theme: the island is black there too.
events_case() {
    local name=$1 during='workspaces agentsUsage agentsReset event microphone layout network volume battery'
    shift
    start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_EVENT=volume,charging "$@"
    until_holds 100 sh -c "grep -q 'PROBE event HEADLESS-1 volume' '$work/shell.log'"
    pause 0.3
    expect "$name: a change of volume takes the face of the centre" "$(last_bar HEADLESS-1)" "HEADLESS-1 top 40 1280x40 $during"
    expect "$name: on every output" "$(last_bar HEADLESS-2)" "HEADLESS-2 top 40 1920x40 $during"
    expect "$name: the zone is what it was" "$(rects)" '"rect":{"x":0,"y":40,"width":1280,"height":680} "rect":{"x":1280,"y":40,"width":1920,"height":1040} '
    picture "$name-volume" HEADLESS-1
    until_holds 100 sh -c "grep -q 'PROBE event HEADLESS-1 charging' '$work/shell.log'"
    pause 0.3
    expect "$name: the charger waited for its turn" "$(last_bar HEADLESS-1)" "HEADLESS-1 top 40 1280x40 $during"
    picture "$name-charging" HEADLESS-1
    until_holds 100 sh -c "grep -q 'PROBE event HEADLESS-1 none' '$work/shell.log'"
    pause 0.3
    expect "$name: one at a time, in order, then none" "$(grep 'PROBE event HEADLESS-1' "$work/shell.log" | sed 's/.*HEADLESS-1 //' | tr '\n' ' ')" "volume charging none "
    expect "$name: the face is back" "$(last_bar HEADLESS-1)" "HEADLESS-1 top 40 1280x40 $everything"
    expect "$name: the log names each event once" "$(grep -c 'island: the event' "$work/shell.log")" 4
    expect "$name: no error of QML" "$(qml_errors)" ""
    stop_shell
}
events_case event
events_case event-light RACHI_PROBE_THEME="$work/theme-light.json"

# A Bluetooth device that becomes connected: its name and the charge it tells, with the icon of what it is.
start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-en.json" RACHI_PROBE_EVENT=device
until_holds 100 sh -c "grep -q 'PROBE event HEADLESS-1 device' '$work/shell.log'"
pause 0.3
expect "device: connected, it takes the face of the centre" "$(last_bar HEADLESS-1)" "HEADLESS-1 top 40 1280x40 workspaces agentsUsage agentsReset event microphone layout network volume battery"
expect "device: said with its name, its icon and its charge" "$(grep 'PROBE event-face HEADLESS-1' "$work/shell.log" | tail -1 | sed 's/.*HEADLESS-1 //')" "headphones|Buds|80%"
picture event-device HEADLESS-1
until_holds 100 sh -c "grep -q 'PROBE event HEADLESS-1 none' '$work/shell.log'"
pause 0.3
expect "device: the face is back" "$(last_bar HEADLESS-1)" "HEADLESS-1 top 40 1280x40 $everything"
expect "device: no error of QML" "$(qml_errors)" ""
stop_shell

# The texts of the other language.
start_shell "$repo/apps/rachi-shell/tests/bar-shell-probe.qml" RACHI_PROBE_I18N="$work/i18n-ru.json"
until_holds 100 sh -c "[ \"\$(grep -c 'PROBE bar HEADLESS-[12] ' '$work/shell.log')\" -ge 2 ]"
pause 0.3
expect "ru: the bar with every module" "$(last_bar HEADLESS-1)" "HEADLESS-1 top 40 1280x40 $everything"
picture islands-ru HEADLESS-1
stop_shell

# shell.qml itself. The stand-in `rachi` prints the prepared answers; the sockets of the daemons are not
# named and the services of the machine are out of reach, so the clock is the one source that answers.
# Every call is written down, and the answers say that the user's theme, language file and plugins are not
# there yet (`pending`): that is the state in which the shell used to ask again from time to time (M9 T83).
cat > "$work/bin/rachi" << RACHI
#!/bin/sh
echo "\$1 \$2" >> "$work/calls"
case "\$1 \$2" in
"theme show") sed 's/"pending": false/"pending": true/' "$work/theme.json" ;;
"i18n show") sed 's/"pending": false/"pending": true/' "$work/i18n-en.json" ;;
"bar show") cat "$work/bar.json" ;;
"plugin loads") echo '{"generation":0,"entries":[],"watch":[],"pending":true,"released":[]}' ;;
*) exit 2 ;;
esac
RACHI
calls() {
    wc -l < "$work/calls"
}
chmod +x "$work/bin/rachi"
start_shell "$repo/apps/rachi-shell"
kept='"rect":{"x":0,"y":0,"width":1280,"height":680} "rect":{"x":1280,"y":0,"width":1920,"height":1040} '
until_holds 150 rects_are "$kept"
pause 0.5
expect "shell.qml: the bar where the settings say, on each output" "$(rects)" "$kept"
expect "shell.qml: the shell runs" "$(kill -0 "$shell_pid" 2> /dev/null && echo yes)" yes
expect "shell.qml: no error of QML" "$(qml_errors)" ""
expect "shell.qml: no warning of a font or a binding" "$(grep -c 'QFont\|QML ' "$work/shell.log")" 0
picture shell-qml HEADLESS-1
# At rest the shell asks nothing again: over more than the half minute its hosts used to wait, no command runs.
expect "shell.qml: each command was asked once at start" "$(sort "$work/calls" | tr '\n' ',')" "bar show,i18n show,plugin loads,theme show,"
asked="$(calls)"
pause 32
expect "shell.qml: nothing is asked again in 32 s at rest" "$(($(calls) - asked))" 0
stop_shell

# Without an answer about the bar the defaults stand: islands at the top.
mv "$work/bin/rachi" "$work/bin/rachi-answers"
cat > "$work/bin/rachi" << RACHI
#!/bin/sh
case "\$1 \$2" in
"bar show")
    echo '{"error":{"id":"module.unsupported","message":"no shell is enabled"}}'
    exit 6
    ;;
*) exec "$work/bin/rachi-answers" "\$@" ;;
esac
RACHI
chmod +x "$work/bin/rachi"
start_shell "$repo/apps/rachi-shell"
kept='"rect":{"x":0,"y":40,"width":1280,"height":680} "rect":{"x":1280,"y":40,"width":1920,"height":1040} '
until_holds 150 rects_are "$kept"
pause 0.3
expect "shell.qml: a refused bar command leaves the defaults" "$(rects)" "$kept"
expect "shell.qml: and says so once" "$(grep -c 'the bar keeps its defaults' "$work/shell.log")" 1

# The sections of shell.qml itself. No service of the machine is in reach, so the end island has nothing to
# show and is not on the bar: its sections are offered by the centre (D-007). A press on the central island
# opens an island surface, a press inside keeps it, Escape closes it. sway lists no layer surfaces, so the
# surfaces are counted in what the shell itself asks of the compositor (WAYLAND_DEBUG): one request per
# surface made.
island_surfaces() {
    grep -c 'get_layer_surface(.*"rachi-island"' "$work/shell.log"
}
island_surfaces_are() {
    [ "$(island_surfaces)" = "$1" ]
}
stop_shell
start_shell "$repo/apps/rachi-shell" WAYLAND_DEBUG=client
until_holds 150 rects_are "$kept"
pause 0.5
start_input
expect "shell.qml: every source could be made" "$(grep 'is left out' "$work/shell.log" | cut -c1-300)" ""
expect "shell.qml: the log names the sections" "$(grep -c 'island: the sections are controls, volume, music, timer, agents, system, notifications, alert, toasts$' "$work/shell.log")" 1
expect "shell.qml: the bars are asked for and counted" "$(grep -c 'get_layer_surface(.*"rachi-bar"' "$work/shell.log") $(island_surfaces)" "2 0"
act press 640 24
until_holds 50 island_surfaces_are 1
expect "shell.qml: a press on the central island opens an island surface" "$(island_surfaces)" 1
expect "shell.qml: the log says what the press found" "$(grep -c 'island: a press on island .* has music' "$work/shell.log")" 1
expect "shell.qml: and that the bar was pressed, on which output" "$(grep -c 'island: a press on the bar of HEADLESS-1' "$work/shell.log")" 1
expect "shell.qml: the zone is unchanged under it" "$(rects)" "$kept"
picture shell-qml-island HEADLESS-1
act press 640 40
pause 0.5
expect "shell.qml: a press inside keeps it" "$(island_surfaces)" 1
act escape
pause 1
act press 640 24
until_holds 50 island_surfaces_are 2
expect "shell.qml: Escape after a press inside closes it: the next press opens another" "$(island_surfaces) $(qml_errors)" "2 "
stop_input
stop_shell

# The setting "one central island" on its way through shell.qml itself: `rachi bar show` answers
# `islands: "one"`, and the shell says in its log that the bar of each output is one island; the zone is the
# one of the islands at the top.
mv "$work/bin/rachi-answers" "$work/bin/rachi"
echo '{"resolved":{"look":{"preset":"islands","position":"top","size":"m","islands":"one"},"lanes":{},"warnings":[]},"sources":{"desktop":null,"layout":null,"agents":null,"notify":null}}' > "$work/bar.json"
start_shell "$repo/apps/rachi-shell"
until_holds 150 rects_are "$kept"
pause 0.5
expect "shell.qml: one central island when the settings say so, on each output" "$(grep -c 'bar: a single central island on HEADLESS-[12]$' "$work/shell.log") $(rects)" "2 $kept"
expect "shell.qml: no error of QML with one island" "$(qml_errors)" ""
picture shell-qml-one HEADLESS-1
stop_shell

# The lanes on their way through shell.qml itself (M9 T85): `rachi bar show` gives the order of the main bar
# and the override of one monitor, and each output's bar takes its own. Only the clock has a source here, so
# the log says what each bar was given and the picture shows the centre.
python3 -I - "$work/bar.json" << 'PYTHON'
import json
import sys

main = {"start": ["workspaces", "agentsReset", "agentsUsage"], "center": ["date", "clock", "media", "timer", "bars"], "end": ["battery", "volume", "network", "layout", "microphone"]}
own = {"start": ["workspaces"], "center": ["clock"], "end": ["volume", "battery"]}
look = {"preset": "islands", "position": "top", "size": "m", "islands": "small", "background": "clear", "opacity": 0.9}
bar = {"resolved": {"look": look, "lanes": main, "warnings": []}, "monitors": {"HEADLESS-2": own}, "sources": {"desktop": None, "layout": None, "agents": None, "notify": None}}
with open(sys.argv[1], "w", encoding="utf-8") as file:
    json.dump(bar, file)
PYTHON
start_shell "$repo/apps/rachi-shell"
until_holds 150 rects_are "$kept"
pause 0.5
expect "shell.qml: the first output has the lanes of the main bar" "$(grep -c 'bar: the lanes of HEADLESS-1 are {"start":\["workspaces","agentsReset","agentsUsage"\],"center":\["date","clock",' "$work/shell.log")" 1
expect "shell.qml: the second output has its own override" "$(grep -c 'bar: the lanes of HEADLESS-2 are {"start":\["workspaces"\],"center":\["clock"\],"end":\["volume","battery"\]}' "$work/shell.log")" 1
expect "shell.qml: no error of QML with lanes" "$(qml_errors)" ""
picture shell-qml-lanes HEADLESS-1
stop_shell

if [ "$failures" -ne 0 ]; then
    echo "--- the last log of the shell ---"
    tail -30 "$work/shell.log"
fi
echo "bar-shell-test: $failures failed"
[ "$failures" -eq 0 ]
