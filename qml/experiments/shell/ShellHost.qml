import QtQml
import Quickshell.Io
import Rachi.Ui

// The fallback adapter (experiment 8, part 3): fills the Rachi.Ui singletons from `rachi-core-serve` over a
// Unix socket, with no Rachi.Core import. Rust reads and checks Theme.json; this file reads no file.
QtObject {
    id: host

    property string socketPath
    property string error: ""
    property int generation: 0

    function receive(line) {
        const reply = JSON.parse(line)
        if (reply.catalog !== undefined) {
            I18n.catalog = reply.catalog
            return
        }
        host.error = reply.error === undefined ? "" : reply.error
        if (reply.theme !== undefined)
            host.fill(reply.theme)
        host.generation++
    }

    function fill(flat) {
        for (const path of Object.keys(flat)) {
            const parts = path.split(".")
            let target = Theme
            for (const part of parts.slice(0, -1))
                target = target[part]
            target[parts[parts.length - 1]] = flat[path]
        }
    }

    function ask(request) {
        socket.write(JSON.stringify(request) + "\n")
        socket.flush()
    }

    property Socket socket: Socket {
        path: host.socketPath
        connected: host.socketPath !== ""
        parser: SplitParser {
            onRead: line => host.receive(line)
        }
        onConnectedChanged: {
            if (!connected)
                return
            host.ask({ get: "catalog", lang: "en" })
            host.ask({ watch: "theme" })
        }
    }
}
