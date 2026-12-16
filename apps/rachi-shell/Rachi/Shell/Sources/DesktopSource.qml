import QtQml
import Rachi.Shell.Ipc

// The desktop source of the bar: the workspaces as `rachi-wmd` gives them (topic `wm.event` on `wm.sock`,
// 04.1). The state of the subscription carries the list; an event says that something moved, and the list
// is asked again as a whole (`wm.workspaces`), because the events have no word for a workspace that went.
// Nothing is polled. `focus(id)` asks the daemon to show a workspace (`wm.focus`). Not available until the
// daemon answered, and again when it goes.
QtObject {
    id: source

    property string path
    property var workspaces: null
    readonly property bool available: client.ready && Array.isArray(workspaces)
    readonly property string topic: "wm.event"
    readonly property string listTopic: "wm.workspaces"

    function focus(id) {
        if (client.ready)
            client.send("wm.focus", { target: "workspace", id: id })
    }

    function take(state) {
        const desktop = state ? state[source.topic] : undefined
        source.workspaces = desktop && Array.isArray(desktop.workspaces) ? desktop.workspaces : null
    }

    // Several events of one change (a window moved between two workspaces) are one question.
    property Timer ask: Timer {
        interval: 0
        onTriggered: if (client.ready) client.send(source.listTopic, {})
    }

    property IpcClient client: IpcClient {
        path: source.path
        topics: [source.topic]
        onStateReceived: state => source.take(state)
        onEventReceived: (topic, data) => {
            if (topic === source.topic && data.event !== "window_focused" && data.event !== "layout_changed")
                source.ask.restart()
        }
        onResponseReceived: (topic, data) => {
            if (topic === source.listTopic && Array.isArray(data))
                source.workspaces = data
        }
        onReadyChanged: if (!ready) source.workspaces = null
    }
}
