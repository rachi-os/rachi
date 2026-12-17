# shellcheck shell=bash
# Sourced, not run. The environment of every Qt program, compositor or D-Bus client a script of this
# repository starts, so that none can start or reach a service of the machine it runs on: nothing inherited
# but a short list, a home and a runtime directory of its own, both buses and the accessibility bus at an
# address where nothing listens, no accessibility bridge, no portal.
# tools/rachi-dev/tests/host_isolation.rs fails when a script starts such a program without it.
#
#   isolated_env <directory>   fills the array `isolated` (`env -i NAME=value ...`) and makes the directories;
#                              run a program as "${isolated[@]}" [NAME=value ...] program ...
isolated=()
isolated_env() {
    local home=$1 name
    mkdir -p "$home/run" "$home/.config" "$home/.cache" "$home/.local/share" "$home/.local/state"
    chmod 700 "$home/run"
    isolated=(env -i HOME="$home" XDG_RUNTIME_DIR="$home/run" XDG_CONFIG_HOME="$home/.config"
        XDG_CACHE_HOME="$home/.cache" XDG_DATA_HOME="$home/.local/share" XDG_STATE_HOME="$home/.local/state"
        DBUS_SESSION_BUS_ADDRESS="unix:path=$home/run/no-bus" DBUS_SYSTEM_BUS_ADDRESS="unix:path=$home/run/no-bus"
        AT_SPI_BUS_ADDRESS="unix:path=$home/run/no-bus" PIPEWIRE_REMOTE="$home/run/no-pipewire"
        NO_AT_BRIDGE=1 QT_NO_XDG_DESKTOP_PORTAL=1 QT_ACCESSIBILITY=0 QS_DISABLE_CRASH_HANDLER=1)
    # Where programs, libraries, fonts and QML modules are, and the language: kept when set.
    for name in PATH LANG LC_ALL TMPDIR LD_LIBRARY_PATH FONTCONFIG_FILE FONTCONFIG_PATH QT_PLUGIN_PATH QML_IMPORT_PATH QML2_IMPORT_PATH; do
        [ -n "${!name:-}" ] && isolated+=("$name=${!name}")
    done
    return 0
}
