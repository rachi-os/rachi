import QtQuick
import Quickshell
import Quickshell.Io

// The host adapter of the lock: the QML does no process work of its own (ADR-0018 p. 7), it starts
// rachi-lock-bridge and talks to it over that process's anonymous standard input and output. A
// password goes into the pipe only; the bridge asks the checking child and answers one line.
Scope {
    id: host

    signal granted
    signal denied

    function check(password) {
        bridge.write("check " + password + "\n")
    }

    function report(state) {
        bridge.write(state + "\n")
    }

    Process {
        id: bridge

        command: ["rachi-lock-bridge"]
        running: true
        stdinEnabled: true

        stdout: SplitParser {
            onRead: line => line === "granted" ? host.granted() : host.denied()
        }
    }
}
