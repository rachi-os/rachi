import QtQml
import Rachi.Shell.Ipc

// The layout source of the bar: the keyboard layout in force as `rachi-inputd` publishes it (topic
// `input.layout`, 19.2): `name` (`ru`) and `short` (`RU`), the state first and every change after it. Not
// available until the daemon answered, and again when it goes.
QtObject {
    id: source

    property string path
    property string name
    property string short
    readonly property bool available: client.ready && short !== ""
    readonly property string topic: "input.layout"

    function take(layout) {
        const known = layout !== null && typeof layout === "object"
        source.name = known && typeof layout.name === "string" ? layout.name : ""
        source.short = known && typeof layout.short === "string" ? layout.short : ""
    }

    property IpcClient client: IpcClient {
        path: source.path
        topics: [source.topic]
        onStateReceived: state => source.take(state ? state[source.topic] : null)
        onEventReceived: (topic, data) => {
            if (topic === source.topic)
                source.take(data)
        }
        onReadyChanged: if (!ready) source.take(null)
    }
}
