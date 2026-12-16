import QtQml
import Quickshell.Io

// The host adapter of the shell to one `rachi-ipc` daemon (crates/rachi-ipc): connects to a Unix socket, waits for
// `hello`, subscribes to `topics` with `sub`, then reports the state of every topic once and every event after it.
// When the daemon goes away (a restart, a crash) it reconnects with a doubling delay and subscribes again, so
// `stateReceived` fires once for every connection. The answer to a request made with `send` is reported by
// `responseReceived`. Without a `path` nothing is tried; a path given later is opened then. The wire is one JSON
// document per line; no logic over data here.
QtObject {
    id: client

    property string path
    property var topics: []
    property bool ready: false
    property string error: ""
    property int minRetryMs: 250
    property int maxRetryMs: 5000
    property int retryMs: minRetryMs

    signal stateReceived(var state)
    signal eventReceived(string topic, var data)
    signal responseReceived(string topic, var data)

    function open() {
        if (client.path === "" || (socket.path === client.path && socket.connected))
            return
        socket.connected = false
        socket.path = client.path
        socket.connected = true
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
        retry.interval = client.retryMs
        client.retryMs = Math.min(client.retryMs * 2, client.maxRetryMs)
        retry.start()
    }

    property Timer retry: Timer {
        onTriggered: {
            socket.connected = false
            socket.connected = true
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
