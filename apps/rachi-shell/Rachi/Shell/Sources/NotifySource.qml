import QtQml
import Rachi.Shell.Ipc

// The notification source of the sections: do not disturb, as `rachi-notifyd` says it (topic `notify.event`
// on `notify.sock`, 05.1). The state of the subscription carries `dnd`; the event `dnd_changed` says every
// change, whoever asked for it. `set(on)` asks the daemon (`notify.set_dnd`); `dnd` turns when the daemon
// says so, not before. Nothing is polled. Not available until the daemon answered, and again when it goes.
QtObject {
    id: source

    property string path
    property bool known: false
    property bool dnd: false
    readonly property bool available: client.ready && known
    readonly property string topic: "notify.event"

    function set(on) {
        if (client.ready)
            client.send("notify.set_dnd", { on: on === true })
    }

    function take(state) {
        const said = state ? state[source.topic] : undefined
        source.known = said !== null && typeof said === "object" && typeof said.dnd === "boolean"
        source.dnd = source.known && said.dnd
    }

    property IpcClient client: IpcClient {
        path: source.path
        topics: [source.topic]
        onStateReceived: state => source.take(state)
        onEventReceived: (topic, data) => {
            if (topic === source.topic && data !== null && data.type === "dnd_changed" && typeof data.on === "boolean")
                source.dnd = data.on
        }
        onReadyChanged: if (!ready) source.take(null)
    }
}
