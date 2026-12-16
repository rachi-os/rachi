import QtQml
import Rachi.Shell.Ipc

// The agents source of the bar: the limit of the AI agent account in use, from `agentctl daemon` (topic
// `agentctl.status`, spec 10): the state first, the whole status again on every change. Shown is the weekly
// window of the account that is active: `name` of the account, `percent` used, `resetsAt` (milliseconds of
// the epoch; not a number when unknown). Without a daemon, an account or a weekly window there is nothing to
// show and the source is not available. The status is walked by the two instantiators, not by a loop.
QtObject {
    id: source

    property string path
    property var accounts: []
    property string name
    property real percent: NaN
    property real resetsAt: NaN
    readonly property bool available: client.ready && name !== "" && Number.isFinite(percent)
    readonly property string topic: "agentctl.status"
    readonly property string window: "weekly"

    function take(status) {
        source.name = ""
        source.percent = NaN
        source.resetsAt = NaN
        source.accounts = status !== null && typeof status === "object" && Array.isArray(status.accounts) ? status.accounts : []
    }

    function show(account, limit) {
        if (limit.kind !== source.window || typeof limit.used !== "number")
            return
        source.name = account
        source.percent = limit.used * 100
        source.resetsAt = typeof limit.resetsAtMs === "number" ? limit.resetsAtMs : NaN
    }

    property Instantiator walk: Instantiator {
        model: source.accounts
        delegate: QtObject {
            id: account

            required property var modelData
            // A list inside a model entry is not a JavaScript array any more, so it is not asked whether it is one.
            readonly property bool used: modelData.active === true && typeof modelData.limits === "object" && modelData.limits !== null

            property Instantiator limits: Instantiator {
                model: account.used ? account.modelData.limits : []
                delegate: QtObject {
                    required property var modelData
                    Component.onCompleted: source.show(account.modelData.name, modelData)
                }
            }
        }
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
