#!/usr/bin/env bash
# Checks the session configuration of niri (spec 08.1, ADR-0068) as the defaults layer and the program of the
# user unit have it: the template puts the two layers in order with relative paths, the file `rachi wm generate`
# makes in a temporary home starts nothing, runs only programs the image brings and binds the keys of the
# session, and the program the user unit runs lays a home, generates the binds and never replaces a file. With niri
# at hand (`$RACHI_NIRI`, else `niri` on the PATH) the configuration is laid out as in a home and
# `niri validate` reads it: alone, with a user's file, with a user's file that is wrong, and without the
# generated file. The compositor never runs. `rachi` is built once and put first on the PATH of everything
# below; HOME and XDG_CONFIG_HOME are temporary, nothing of the host is read or written.
# shellcheck disable=SC2016
set -euo pipefail
cd "$(dirname "$0")/../.."

defaults=dotfiles/apps/niri
template="$defaults/config.template.kdl"
laying=distributions/arch/packaging/rachi-mod-wm-niri/rachi-niri-config
image_packages=distributions/arch/iso/rachios/packages.x86_64
failures=0

expect() {
    local description="$1"
    shift
    if "$@" >/dev/null 2>&1; then
        echo "ok   $description"
    else
        echo "FAIL $description"
        failures=$((failures + 1))
    fi
}

cargo build -q -p rachi
tools="$(mktemp -d)"
ln -s "${CARGO_TARGET_DIR:-$PWD/target}/debug/rachi" "$tools/rachi"
trap 'rm -rf "$tools" "${home:-}" "${work:-}" "${made:-}"' EXIT
# run_clean <home> <command>...: a command with nothing of the host's environment but the built `rachi`.
run_clean() {
    local in_home="$1"
    shift
    env -i PATH="$tools:/usr/bin" HOME="$in_home" XDG_CONFIG_HOME="$in_home/.config" "$@"
}

# The template: the two layers, in the order that makes the later one win, by relative paths.
includes="$(grep -vE '^\s*(//|$)' "$template")"
expect "the template holds the two includes in order and nothing else" test "$includes" = 'include "rachi-wm.kdl"
include optional=true "../rachi/niri/user.kdl"'
expect "the generated file of the template is the one rachi-wm makes" \
    grep -qxF 'pub const CONFIG_FILE: &str = "rachi-wm.kdl";' crates/rachi-wm/src/bridge/config.rs
expect "the template names no absolute path" bash -c "! grep -vE '^\s*//' $template | grep -qE '\"(/|~)'"
expect "the hand-written base is gone" test ! -e "$defaults/base.kdl"

# The generated file of the defaults, made in an empty temporary home.
made="$(mktemp -d)"
expect "rachi wm generate makes the file in an empty home" run_clean "$made" rachi wm generate
generated="$made/.config/niri/rachi-wm.kdl"
expect "the generated file is there and not empty" test -s "$generated"
expect "a second generation writes nothing" bash -c "! env -i PATH='$tools:/usr/bin' HOME='$made' XDG_CONFIG_HOME='$made/.config' rachi wm generate | grep -q written"
expect "the generated file names no absolute path" bash -c "! grep -vE '^\s*//' $generated | grep -qE '\"(/|~)'"

# What was in the base besides binds is in the generated file.
expect "the generated file taps on the touchpad" grep -qxE '\s+tap' "$generated"
expect "the generated file scrolls naturally" grep -qxE '\s+natural-scroll' "$generated"
expect "the generated file skips the hotkey overlay at startup" grep -qxE '\s+skip-at-startup' "$generated"

# It starts nothing: what a session runs besides the compositor is a user unit.
expect "the generated file starts no program with the session" bash -c "! grep -vE '^\s*//' $generated | grep -q 'spawn-at-startup\|spawn-sh-at-startup'"
expect "the generated file sets no layout switch of its own: rachi-inputd switches" bash -c "! grep -vE '^\s*//' $generated | grep -q 'grp:'"

# Every program a bind runs is one the image has: `rachi` is ours, the others are in its list or come
# with a package of it (wpctl with wireplumber).
programs="$(grep -vE '^\s*//' "$generated" | grep -oE 'spawn "[^"]+"' | sed 's/spawn "\(.*\)"/\1/' | sort -u)"
expect "the generated file runs programs" test -n "$programs"
for program in $programs; do
    case "$program" in
        rachi) expect "the bind program rachi is our own" grep -qx 'name = "rachi"' distributions/arch/packaging/files.toml ;;
        wpctl) expect "the bind program wpctl comes with wireplumber" grep -qxF wireplumber "$image_packages" ;;
        *) expect "the bind program $program is a package of the image" grep -qxF "$program" "$image_packages" ;;
    esac
done
expect "no bind runs a shell line" bash -c "! grep -vE '^\s*//' $generated | grep -q 'spawn-sh'"

# The binds the session is used by.
bind() {
    expect "the generated file binds $1 to: $2" grep -qE "^\s*${1//+/\\+} .*\{ $2; \}" "$generated"
}
bind 'Mod+Space' 'spawn "fuzzel"'
bind 'Mod+Return' 'spawn "alacritty"'
bind 'Mod+Ctrl+L' 'spawn "rachi" "lock"'
bind 'Mod+Alt+Comma' 'spawn "rachi" "notify" "dismiss" "--last"'
bind 'Mod+Shift+Comma' 'spawn "rachi" "notify" "dismiss" "--all"'
bind 'Mod+Ctrl+Alt+Comma' 'spawn "rachi" "notify" "dnd" "toggle"'
bind 'Mod+K' 'show-hotkey-overlay'
bind 'Mod+W' 'close-window'
bind 'Mod+Q' 'close-window'
bind 'Mod+F' 'fullscreen-window'
bind 'Mod+T' 'toggle-window-floating'
bind 'Mod+0' 'focus-workspace 10'
bind 'Mod+Shift+0' 'move-window-to-workspace 10'
bind 'Mod+Tab' 'focus-workspace-down'
bind 'Print' 'screenshot'
for number in 1 2 3 4 5 6 7 8 9; do
    bind "Mod+$number" "focus-workspace $number"
    bind "Mod+Shift+$number" "move-window-to-workspace $number"
done
keys="$(grep -vE '^\s*//' "$generated" | sed -n '/^binds {/,/^}/p' | grep -oE '^\s+[A-Za-z0-9_+]+' | tr -d ' ')"
expect "no key is bound twice in the generated file" bash -c "! sort <<< '$keys' | uniq -d | grep -q ."
# The chords of the layout modes (spec 04.2).
bind 'Mod+Alt+S' 'spawn "rachi" "layout" "set" "scrolling"'
bind 'Mod+Alt+T' 'spawn "rachi" "layout" "set" "tiling"'
bind 'Mod+Alt+F' 'spawn "rachi" "layout" "set" "floating"'
bind 'Mod+Alt+L' 'spawn "rachi" "layout" "next"'

# With niri: the configuration as it lies in a home.
niri="${RACHI_NIRI:-$(command -v niri || true)}"
if [ -z "$niri" ]; then
    echo "skip niri validate: no niri here (set RACHI_NIRI); the VM scenario validates on the image"
else
    home="$(mktemp -d)"
    mkdir -p "$home/.config/niri" "$home/.config/rachi/niri" "$home/run"
    cp "$template" "$home/.config/niri/config.kdl"
    cp "$generated" "$home/.config/niri/rachi-wm.kdl"
    validate() {
        env -i PATH=/usr/bin HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_RUNTIME_DIR="$home/run" \
            "$niri" validate -c "$home/.config/niri/config.kdl"
    }
    refused() {
        ! validate
    }
    expect "niri reads the template with the generated file" validate
    printf 'binds {\n    Mod+Return { spawn "foot"; }\n}\n' > "$home/.config/rachi/niri/user.kdl"
    expect "niri reads it with a user file that binds a key of the generated file again" validate
    echo 'binds { Mod+Return { no-such-action; } }' > "$home/.config/rachi/niri/user.kdl"
    expect "niri refuses it when the user's file is wrong: the check does look" refused
    rm "$home/.config/rachi/niri/user.kdl"
    expect "niri reads it again without the user's file" validate
    rm "$home/.config/niri/rachi-wm.kdl"
    expect "niri refuses it when the generated file is missing" refused
fi

# The program of the user unit, run for real with a home, a configuration directory and a defaults
# directory made here: nothing of the host is written.
work="$(mktemp -d)"
mkdir -p "$work/share/niri" "$work/run"
cp "$template" "$work/share/niri/config.template.kdl"
# lay <home> [<defaults>] [NAME=value...]: the program as the unit runs it, as this user.
lay() {
    local in_home="$1" from="${2:-$work/share}"
    shift
    [ "$#" = 0 ] || shift
    env -i PATH="$tools:/usr/bin" HOME="$in_home" XDG_RUNTIME_DIR="$work/run" RACHI_DEFAULTS_DIR="$from" "$@" "$PWD/$laying"
}
mkdir "$work/empty"
expect "the program lays an empty home" lay "$work/empty"
expect "the home has the configuration of the template" cmp "$template" "$work/empty/.config/niri/config.kdl"
expect "the home has the link to the defaults" test "$(readlink "$work/empty/.config/rachi/defaults")" = "$work/share"
before="$(stat -c '%y %i' "$work/empty/.config/niri/config.kdl")"
expect "the program runs again on a home it laid" lay "$work/empty"
expect "the second run wrote nothing" test "$(stat -c '%y %i' "$work/empty/.config/niri/config.kdl")" = "$before"
expect "an empty home also gets the generated file" cmp "$generated" "$work/empty/.config/niri/rachi-wm.kdl"
generated_before="$(stat -c '%y %i' "$work/empty/.config/niri/rachi-wm.kdl")"
expect "the program runs a third time" lay "$work/empty"
expect "a run with the same wm.toml rewrites nothing" test "$(stat -c '%y %i' "$work/empty/.config/niri/rachi-wm.kdl")" = "$generated_before"

mkdir -p "$work/broken/.config/rachi"
echo 'this is [not toml' > "$work/broken/.config/rachi/wm.toml"
broken() {
    ! lay "$work/broken"
}
expect "a home with a broken wm.toml makes the program exit non-zero" broken
expect "and still gets the file of the defaults" cmp "$generated" "$work/broken/.config/niri/rachi-wm.kdl"

mkdir -p "$work/own/.config/niri" "$work/own/.config/rachi"
echo "the user's own" > "$work/own/.config/niri/config.kdl"
ln -s /elsewhere "$work/own/.config/rachi/defaults"
expect "the program runs on a home that has both" lay "$work/own"
expect "a configuration of the user's own is kept" grep -qxF "the user's own" "$work/own/.config/niri/config.kdl"
expect "a link turned elsewhere is kept, dangling as it is" test "$(readlink "$work/own/.config/rachi/defaults")" = /elsewhere

mkdir -p "$work/linked/.config/niri"
ln -s "$work/linked/nowhere.kdl" "$work/linked/.config/niri/config.kdl"
expect "the program runs on a home whose configuration is a dangling link" lay "$work/linked"
expect "nothing is written through the link" test ! -e "$work/linked/nowhere.kdl"

mkdir "$work/moved"
expect "the program honours XDG_CONFIG_HOME" lay "$work/moved" "$work/share" XDG_CONFIG_HOME="$work/moved/settings"
expect "the configuration is where XDG_CONFIG_HOME says" cmp "$template" "$work/moved/settings/niri/config.kdl"
expect "nothing is laid beside it" test ! -e "$work/moved/.config"

# The packaged template belongs to root and the session to a user: a copy that carries the owner over
# fails there (it did, with the file made and the unit failed). A file of another owner stands in for it.
foreign=""
for candidate in /etc/hostname /etc/passwd /usr/lib/os-release; do
    if [ -f "$candidate" ] && [ -r "$candidate" ] && [ "$(stat -c %u "$candidate")" != "$(id -u)" ]; then
        foreign="$candidate"
        break
    fi
done
if [ -z "$foreign" ]; then
    echo "skip the template of another owner: no readable file of another user here"
else
    mkdir -p "$work/foreign-share/niri" "$work/user"
    ln -s "$foreign" "$work/foreign-share/niri/config.template.kdl"
    expect "the program copies a template that belongs to another user" lay "$work/user" "$work/foreign-share"
    expect "the copy has the content" cmp "$foreign" "$work/user/.config/niri/config.kdl"
    expect "the copy is a file of the user's own" \
        test "$(stat -c '%u %F' "$work/user/.config/niri/config.kdl")" = "$(id -u) regular file"
fi

mkdir "$work/bare"
missing() {
    ! lay "$work/bare" "$work/no-defaults"
}
expect "without a template the program fails and says so to the unit" missing
expect "and leaves no empty configuration behind" test ! -e "$work/bare/.config/niri/config.kdl"

[ "$failures" = 0 ] || { echo "$failures failed" >&2; exit 1; }
