#!/usr/bin/env bash
# Checks the session configuration of niri (spec 08.1) as the defaults layer has it: the template puts
# the layers in order with relative paths, the base starts nothing and runs only programs the lists of
# the image bring, and the program the user unit runs lays a home and never replaces a file. With niri at hand (`$RACHI_NIRI`,
# else `niri` on the PATH) the configuration is laid out as in a home and `niri validate` reads it:
# alone, with a user's file, and with a user's file that is wrong. Nothing of the host is read or written.
# shellcheck disable=SC2016
set -euo pipefail
cd "$(dirname "$0")/../.."

defaults=dotfiles/apps/niri
base="$defaults/base.kdl"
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

# The template: the three layers, in the order that makes the later one win, by relative paths.
includes="$(grep -vE '^\s*(//|$)' "$template")"
expect "the template holds the three layers in order and nothing else" test "$includes" = 'include "../rachi/defaults/niri/base.kdl"
include optional=true "rachi-wm.kdl"
include optional=true "../rachi/niri/user.kdl"'
expect "the generated file of the template is the one rachi-wm makes" \
    grep -qxF 'pub const CONFIG_FILE: &str = "rachi-wm.kdl";' crates/rachi-wm/src/bridge/config.rs
for file in "$base" "$template"; do
    expect "$file names no absolute path" bash -c "! grep -vE '^\s*//' $file | grep -qE '\"(/|~)'"
done

# The base starts nothing: what a session runs besides the compositor is a user unit.
expect "the base starts no program with the session" bash -c "! grep -vE '^\s*//' $base | grep -q 'spawn-at-startup\|spawn-sh-at-startup'"
expect "the base sets no layout switch of its own: rachi-inputd switches" bash -c "! grep -vE '^\s*//' $base | grep -q 'grp:'"

# Every program a bind runs is one the image has: `rachi` is ours, the others are in its list or come
# with a package of it (wpctl with wireplumber).
programs="$(grep -vE '^\s*//' "$base" | grep -oE 'spawn "[^"]+"' | sed 's/spawn "\(.*\)"/\1/' | sort -u)"
expect "the base runs programs" test -n "$programs"
for program in $programs; do
    case "$program" in
        rachi) expect "the bind program rachi is our own" grep -qx 'name = "rachi"' distributions/arch/packaging/files.toml ;;
        wpctl) expect "the bind program wpctl comes with wireplumber" grep -qxF wireplumber "$image_packages" ;;
        *) expect "the bind program $program is a package of the image" grep -qxF "$program" "$image_packages" ;;
    esac
done
expect "no bind runs a shell line" bash -c "! grep -vE '^\s*//' $base | grep -q 'spawn-sh'"

# The binds the session is used by.
bind() {
    expect "the base binds $1 to: $2" grep -qE "^\s*${1//+/\\+} .*\{ $2; \}" "$base"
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
keys="$(grep -vE '^\s*//' "$base" | sed -n '/^binds {/,/^}/p' | grep -oE '^\s+[A-Za-z0-9_+]+' | tr -d ' ')"
expect "no key is bound twice in the base" bash -c "! sort <<< '$keys' | uniq -d | grep -q ."
# The chords of the generated file (the layout modes, spec 04.2) are not the base's to bind.
for chord in 'Mod+Alt+S' 'Mod+Alt+T' 'Mod+Alt+F' 'Mod+Alt+L'; do
    expect "the base leaves $chord to the generated file" bash -c "! grep -qxF '$chord' <<< '$keys'"
done

# With niri: the configuration as it lies in a home.
niri="${RACHI_NIRI:-$(command -v niri || true)}"
if [ -z "$niri" ]; then
    echo "skip niri validate: no niri here (set RACHI_NIRI); the VM scenario validates on the image"
else
    home="$(mktemp -d)"
    trap 'rm -rf "$home" "${work:-}"' EXIT
    mkdir -p "$home/.config/niri" "$home/.config/rachi/niri" "$home/run"
    ln -s "$PWD/dotfiles/apps" "$home/.config/rachi/defaults"
    cp "$template" "$home/.config/niri/config.kdl"
    validate() {
        env -i PATH=/usr/bin HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_RUNTIME_DIR="$home/run" \
            "$niri" validate -c "$home/.config/niri/config.kdl"
    }
    refused() {
        ! validate
    }
    expect "niri reads the configuration with no generated and no user file" validate
    printf 'binds {\n    Mod+Return { spawn "foot"; }\n    Mod+Alt+F { spawn "rachi" "layout" "set" "floating"; }\n}\n' \
        > "$home/.config/rachi/niri/user.kdl"
    cp "$home/.config/rachi/niri/user.kdl" "$home/.config/niri/rachi-wm.kdl"
    expect "niri reads it with a generated file and a user file that bind a key of the base again" validate
    echo 'binds { Mod+Return { no-such-action; } }' > "$home/.config/rachi/niri/user.kdl"
    expect "niri refuses it when the user's file is wrong: the check does look" refused
    rm "$home/.config/rachi/niri/user.kdl" "$home/.config/rachi/defaults"
    expect "niri refuses it without the link to the defaults" refused
fi

# The program of the user unit, run for real with a home, a configuration directory and a defaults
# directory made here: nothing of the host is written.
work="$(mktemp -d)"
trap 'rm -rf "$work" "${home:-}"' EXIT
mkdir -p "$work/share/niri"
cp "$template" "$work/share/niri/config.template.kdl"
# lay <home> [<defaults>] [NAME=value...]: the program as the unit runs it, as this user.
lay() {
    local in_home="$1" from="${2:-$work/share}"
    shift
    [ "$#" = 0 ] || shift
    env -i PATH=/usr/bin HOME="$in_home" RACHI_DEFAULTS_DIR="$from" "$@" "$PWD/$laying"
}
mkdir "$work/empty"
expect "the program lays an empty home" lay "$work/empty"
expect "the home has the configuration of the template" cmp "$template" "$work/empty/.config/niri/config.kdl"
expect "the home has the link to the defaults" test "$(readlink "$work/empty/.config/rachi/defaults")" = "$work/share"
before="$(stat -c '%y %i' "$work/empty/.config/niri/config.kdl")"
expect "the program runs again on a home it laid" lay "$work/empty"
expect "the second run wrote nothing" test "$(stat -c '%y %i' "$work/empty/.config/niri/config.kdl")" = "$before"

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
