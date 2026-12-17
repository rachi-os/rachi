import QtQml
import Quickshell.Services.Pipewire

// The source of the sound of programs: the playback streams of PipeWire (ADR-0065: sound per program is
// handled by the shell itself over PipeWire and WirePlumber, no service of ours). `streams` holds one object
// per stream that plays now: `name` (what the program calls itself, else the name of its stream), `percent`
// (100 at full volume) and `set(percent)`, which asks that stream for a volume, never above 100. The streams
// come and go by themselves and PipeWire sends their changes; nothing is polled. Without PipeWire the source
// is not available.
QtObject {
    id: source

    readonly property bool available: Pipewire.ready
    // The streams by the id of their node; `streams` and `nodes` are its values.
    property var listed: ({})
    readonly property var streams: Object.values(listed)
    property var tracked: ({})
    readonly property var nodes: Object.values(tracked)

    // `kept` with `key` set to `value`, or without it when `value` is null.
    function put(kept, key, value) {
        const next = Object.assign({}, kept)
        if (value === null)
            delete next[key]
        else
            next[key] = value
        return next
    }

    // The properties of a node are kept fresh only while something tracks it.
    property PwObjectTracker tracker: PwObjectTracker {
        objects: source.nodes
    }

    property Instantiator playing: Instantiator {
        model: Pipewire.nodes
        delegate: QtObject {
            id: stream

            required property var modelData
            readonly property string key: String(modelData.id)
            readonly property bool plays: (modelData.type & PwNodeType.AudioOutStream) === PwNodeType.AudioOutStream
                && modelData.audio !== null
            readonly property string program: modelData.properties["application.name"] ?? ""
            readonly property string name: program !== "" ? program
                : modelData.description !== "" ? modelData.description : modelData.name
            readonly property real percent: plays ? modelData.audio.volume * 100 : NaN
            property bool counted: false

            function set(percent) {
                if (plays && Number.isFinite(percent))
                    modelData.audio.volume = Math.max(0, Math.min(100, percent)) / 100
            }

            function list(on) {
                if (on === counted)
                    return
                counted = on
                source.listed = source.put(source.listed, key, on ? stream : null)
                source.tracked = source.put(source.tracked, key, on ? modelData : null)
            }

            onPlaysChanged: list(plays)
            Component.onCompleted: list(plays)
            Component.onDestruction: list(false)
        }
    }
}
