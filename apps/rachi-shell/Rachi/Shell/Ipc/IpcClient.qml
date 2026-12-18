import QtQml
import Quickshell.Io

// The host adapter of the shell to one `rachi-ipc` daemon (crates/rachi-ipc): connects to a Unix socket, waits for
// `hello`, subscribes to `topics` with `sub`, then reports the state of every topic once and every event after it.
// When the daemon goes away (a restart, a crash) it connects and subscribes again, so `stateReceived` fires once
// for every connection. The answer to a request made with `send` is reported by `responseReceived`. Without a
// `path` nothing is tried; a path given later is opened then. The wire is one JSON document per line; no logic
// over data here.
//
// A daemon that is not there costs nothing (M9 T83). A try that fails is followed by a few more with a doubling
// delay (`minRetryMs` up to `maxRetryMs`, under four seconds in all): that covers a daemon that has bound its
// socket and does not listen yet, and one that is being restarted. Then the client rests (`resting`): no timer
// runs. Only then it watches the path of the socket, with a watch made at that moment, and the socket appearing
// there (a daemon binds it anew at every start) begins the tries again. A watch of a path that does not exist
// hears nothing of the entries beside it, so the other sockets of the directory wake nobody. While the directory
// of the socket does not exist either, that directory is watched for instead, and the socket once it is there.
// The directory above that must exist: for a socket two missing directories deep nothing would be seen, and no
// daemon has one (the session's runtime directory is always there).
QtObject {
    id: client

    property string path
    property var topics: []
    property bool ready: false
    property string error: ""
    property int minRetryMs: 250
    property int maxRetryMs: 2000
    property int retryMs: minRetryMs
    // How many times a connection was tried, for the journal and the tests.
    property int attempts: 0

    signal stateReceived(var state)
    signal eventReceived(string topic, var data)
    signal responseReceived(string topic, var data)

    // The directory the socket is in, cut from the path the shell was given: nothing is named here.
    readonly property string directory: path.substring(0, path.lastIndexOf("/"))

    function attempt() {
        client.resting = false
        client.attempts += 1
        socket.connected = false
        socket.path = client.path
        socket.connected = true
    }

    // The first of a few tries; a failure schedules the next one.
    function open() {
        if (client.path === "" || (socket.path === client.path && socket.connected))
            return
        retry.stop()
        client.retryMs = client.minRetryMs
        client.attempt()
    }

    function send(topic, data) {
        socket.write(JSON.stringify({ v: 1, id: topic, kind: "request", topic: topic, data: data }) + "\n")
        socket.flush()
    }

    function receive(line) {
        const message = JSON.parse(line)
        if (message.kind === "event" && message.topic === "hello")
            client.greet(message.data)
        else if (message.kind === "response" && message.topic === "sub")
            client.subscribed(message.data)
        else if (message.kind === "event")
            client.eventReceived(message.topic, message.data)
        else if (message.kind === "response")
            client.responseReceived(message.topic, message.data)
    }

    function greet(hello) {
        if (hello.proto !== 1) {
            client.error = "unsupported protocol " + hello.proto
            socket.connected = false
            return
        }
        client.error = ""
        client.retryMs = client.minRetryMs
        client.send("sub", { topics: client.topics })
    }

    function subscribed(data) {
        if (data.error !== undefined) {
            client.error = data.error.error.id
            return
        }
        client.ready = true
        client.stateReceived(data.state)
    }

    function scheduleRetry() {
        client.ready = false
        if (retry.running || client.path === "")
            return
        if (client.retryMs > client.maxRetryMs) {
            client.rest()
            return
        }
        retry.interval = client.retryMs
        client.retryMs = client.retryMs * 2
        retry.start()
    }

    // After the last delay: nothing runs until the socket appears. Whether its directory is there is asked anew.
    function rest() {
        above.reload()
        client.resting = true
    }

    property Timer retry: Timer {
        onTriggered: client.attempt()
    }

    // The tries ended without a daemon; the watches below stand only meanwhile.
    property bool resting: false
    // The directory of the socket does not exist, as far as its last reading could tell.
    property bool orphan: false

    // The socket: silent until a daemon binds it. Not armed while its directory is missing, because a watch
    // made then would not see the socket appear in a directory made later.
    property FileView appearing: FileView {
        path: client.path
        watchChanges: client.resting && !client.orphan
        printErrors: false
        onFileChanged: client.open()
    }

    // The directory of the socket, watched only while it is missing: once there it would report every entry.
    property FileView above: FileView {
        path: client.directory
        watchChanges: client.resting && client.orphan
        printErrors: false
        onLoadFailed: error => client.orphan = error === FileViewError.FileNotFound
        onFileChanged: {
            client.orphan = false
            client.open()
        }
    }

    property Socket socket: Socket {
        parser: SplitParser {
            onRead: line => client.receive(line)
        }
        onConnectedChanged: {
            if (!connected)
                client.scheduleRetry()
        }
        onError: client.scheduleRetry()
    }

    onPathChanged: client.open()
    Component.onCompleted: client.open()
}
