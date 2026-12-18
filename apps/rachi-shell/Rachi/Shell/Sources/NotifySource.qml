import QtQml
import Rachi.Shell.Bar
import Rachi.Shell.Ipc

// The notification source of the bar and the sections (T63, D-008): `rachi-notifyd` on `notify.sock` (05.1).
// `notify.view` is what the shell draws, worked out by the daemon and sent whole after every change;
// `notify.event` says what came and what went (`NotifyList`). The commands the list asks go to the daemon
// as they are: `notify.dismiss`, `notify.invoke_action`, `notify.set_dnd`, `notify.seen`, `notify.forget`,
// `notify.clear`; nothing changes here before the daemon's next view. Nothing is polled. Not available until
// the daemon answered, and again when it goes.
NotifyList {
    id: source

    property string path
    readonly property bool available: client.ready && known
    readonly property string topic: "notify.view"
    readonly property string events: "notify.event"

    onAsked: (topic, data) => {
        if (client.ready)
            client.send(topic, data)
    }

    property IpcClient client: IpcClient {
        path: source.path
        topics: [source.topic, source.events]
        onStateReceived: state => source.take(state ? state[source.topic] : null)
        onEventReceived: (topic, data) => {
            if (topic === source.topic)
                source.take(data)
            else if (topic === source.events)
                source.hear(data)
        }
        onReadyChanged: if (!ready) source.take(null)
    }
}
