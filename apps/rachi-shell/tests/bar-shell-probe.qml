import QtQuick
import Quickshell
import Rachi.Shell.Bar
import Rachi.Shell.I18n
import Rachi.Shell.Surfaces
import Rachi.Shell.Theme
import Rachi.Ui

// TEST ENTRY, not the shell: the bar of the shell on every output, as `shell.qml` places it, over sources
// that are plain objects with fixed data (the picture of D-006), and one PROBE line per bar with what it
// shows. The theme and the texts come through the real hosts from the two commands the script gives
// (`RACHI_PROBE_THEME`, `RACHI_PROBE_I18N`: files to print). `RACHI_PROBE_PRESET`, `_SIZE` and `_POSITION`
// are the settings; `RACHI_PROBE_BREAK` names sources to take away (`battery,clock`), `RACHI_PROBE_QUIET`
// leaves out what appears only with something to show. Run by scripts/tests/bar-shell-test.sh in a headless
// compositor.
ShellRoot {
    id: root

    readonly property string broken: "," + (Quickshell.env("RACHI_PROBE_BREAK") || "") + ","
    readonly property bool quiet: (Quickshell.env("RACHI_PROBE_QUIET") || "") !== ""

    function kept(name, source) {
        return root.broken.indexOf("," + name + ",") < 0 ? source : null
    }

    ThemeHost {
        id: theme
        command: ["cat", Quickshell.env("RACHI_PROBE_THEME")]
    }

    I18nHost {
        command: ["cat", Quickshell.env("RACHI_PROBE_I18N")]
    }

    SurfaceHost {}

    QtObject {
        id: fixed

        property var desktop: root.kept("desktop", desktopData)
        property var clock: root.kept("clock", clockData)
        property var layout: root.kept("layout", layoutData)
        property var battery: root.kept("battery", batteryData)
        property var network: root.kept("network", networkData)
        property var volume: root.kept("volume", volumeData)
        property var microphone: root.kept("microphone", microphoneData)
        property var media: root.kept("media", mediaData)
        property var agents: root.kept("agents", agentsData)
    }

    QtObject {
        id: desktopData
        property bool available: true
        property var workspaces: [
            { id: 1, name: null, output: "HEADLESS-1", active: false }, { id: 2, name: null, output: "HEADLESS-1", active: true },
            { id: 3, name: null, output: "HEADLESS-1", active: false }, { id: 4, name: null, output: "HEADLESS-1", active: false },
            { id: 5, name: null, output: "HEADLESS-1", active: false }, { id: 6, name: null, output: "HEADLESS-2", active: true },
            { id: 7, name: null, output: "HEADLESS-2", active: false }
        ]
        function focus(id) { console.log("PROBE focus " + id) }
    }
    QtObject { id: clockData; property bool available: true; property date now: new Date(2026, 11, 16, 14, 32, 0) }
    QtObject { id: layoutData; property bool available: true; property string name: "ru"; property string short: "RU" }
    QtObject { id: batteryData; property bool available: true; property real percent: 82; property bool charging: false }
    QtObject { id: networkData; property bool available: true; property string kind: "wifi"; property string name: "home" }
    QtObject { id: volumeData; property bool available: true; property real percent: 45; property bool muted: false }
    QtObject { id: microphoneData; property bool available: true; property bool active: !root.quiet }
    QtObject { id: mediaData; property bool available: true; property bool playing: !root.quiet; property string title: "Says"; property string artist: "Nils Frahm" }
    QtObject { id: agentsData; property bool available: true; property string name: "Claude"; property real percent: 13; property real resetsAt: new Date(2026, 11, 20, 3, 32, 0).getTime() }

    Variants {
        model: Quickshell.screens

        BarOnOutput {
            id: place

            required property var modelData
            // Kept: the screen is taken away before this object goes.
            readonly property string connector: modelData.name
            readonly property Item bar: surface !== null ? surface.item as Item : null
            readonly property string seen: bar === null || bar.width <= 0 ? "" : connector + " " + bar.edge + " "
                + bar.thickness + " " + bar.width + "x" + bar.height + " " + bar.shownNames.trim()

            output: modelData
            hold: theme.generation === 0
            sources: fixed
            preset: Quickshell.env("RACHI_PROBE_PRESET") || "islands"
            density: Quickshell.env("RACHI_PROBE_SIZE") || "m"
            position: Quickshell.env("RACHI_PROBE_POSITION") || "top"

            onSeenChanged: if (seen !== "") console.log("PROBE bar " + seen)
            Component.onDestruction: console.log("PROBE gone " + connector)
        }
    }
}
