import QtQml
import Rachi.Shell.Bar

// The sources of the bar, one per kind of data, in the shape `ShellBar` reads (`desktop`, `clock`, `layout`,
// `battery`, `network`, `volume`, `microphone`, `media`, `agents`), and the ones only the sections of the islands
// read (`bluetooth`, `programs`, and `system`, which runs its command only while its section is open). Each source is a file of its own and is
// made by name: one that cannot be made (a service module of Quickshell is not installed, a mistake in the
// file) is said once and left out, so its module has nothing to show and the rest of the bar is drawn.
// `sockets` are the sockets of the daemons, as `BarSettings` got them; a source without its socket waits.
QtObject {
    id: sources

    property var sockets: ({})
    readonly property bool has: sockets !== null && typeof sockets === "object"

    function socket(name) {
        return has && typeof sockets[name] === "string" ? sockets[name] : ""
    }

    function make(file) {
        const component = Qt.createComponent(file)
        if (component.status === Component.Ready)
            return component.createObject(sources)
        console.error("rachi-shell: a source of the bar is left out: " + component.errorString().trim())
        return null
    }

    function path(source, name) {
        if (source !== null)
            source.path = Qt.binding(() => sources.socket(name))
        return source
    }

    readonly property Clock clock: Clock {}
    // The timer of the shell: one for every output, read by the central island and its section.
    readonly property Countdown timer: Countdown {}
    property var desktop: path(make("DesktopSource.qml"), "desktop")
    property var layout: path(make("LayoutSource.qml"), "layout")
    property var agents: path(make("AgentsSource.qml"), "agents")
    property var battery: make("BatterySource.qml")
    property var network: make("NetworkSource.qml")
    property var volume: make("VolumeSource.qml")
    property var microphone: make("MicrophoneSource.qml")
    property var media: make("MediaSource.qml")
    // Read by the sections of the islands, not by the bar.
    property var bluetooth: make("BluetoothSource.qml")
    property var programs: make("ProgramsSource.qml")
    property var system: make("SystemSource.qml")
    property var notify: path(make("NotifySource.qml"), "notify")
    // `bar.notifications`: where a notification pops (T63); the centre's card is one for every output.
    property string placement: "center"
    readonly property NotifyStage stage: NotifyStage {
        notify: sources.notify
        placement: sources.placement
    }
    readonly property NotifyToasts toasts: NotifyToasts {
        notify: sources.notify
        placement: sources.placement
    }
}
