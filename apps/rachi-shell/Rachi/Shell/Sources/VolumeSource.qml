import QtQml
import Quickshell.Services.Pipewire

// The volume source of the bar: the default output of PipeWire (ADR-0065: sound is handled by the shell
// itself, no service of ours). `percent` is 100 at full volume and more when amplified. Without PipeWire or
// without an output the source is not available. PipeWire sends changes; nothing is polled. `set(percent)`
// asks that output for a volume, never above 100: amplifying is not offered by a level that ends at full.
QtObject {
    id: source

    readonly property var sink: Pipewire.defaultAudioSink
    readonly property bool available: Pipewire.ready && sink !== null && sink.ready && sink.audio !== null
    readonly property real percent: available ? sink.audio.volume * 100 : NaN
    readonly property bool muted: available && sink.audio.muted

    function set(percent) {
        if (available && Number.isFinite(percent))
            sink.audio.volume = Math.max(0, Math.min(100, percent)) / 100
    }

    // The properties of a node are kept fresh only while something tracks it.
    property PwObjectTracker tracker: PwObjectTracker {
        objects: source.sink !== null ? [source.sink] : []
    }
}
