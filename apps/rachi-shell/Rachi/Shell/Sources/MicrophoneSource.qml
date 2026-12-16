import QtQml
import Quickshell.Services.Pipewire

// The microphone source of the bar: `active` while some program has a recording stream in PipeWire
// (ADR-0065). The streams are counted as they come and go; nothing is polled. A stream that records what
// plays (a monitor) counts too: the list does not say which source a stream is fed from.
QtObject {
    id: source

    property int recording: 0
    readonly property bool available: Pipewire.ready
    readonly property bool active: available && recording > 0

    property Instantiator streams: Instantiator {
        model: Pipewire.nodes
        delegate: QtObject {
            required property var modelData
            readonly property bool records: (modelData.type & PwNodeType.AudioInStream) === PwNodeType.AudioInStream
            property bool counted: false

            function count() {
                if (records === counted)
                    return
                counted = records
                source.recording += records ? 1 : -1
            }

            onRecordsChanged: count()
            Component.onCompleted: count()
            Component.onDestruction: if (counted) source.recording -= 1
        }
    }
}
