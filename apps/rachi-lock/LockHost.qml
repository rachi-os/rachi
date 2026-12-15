import QtQuick
import Quickshell
import Quickshell.Io

// The host adapter of the lock: the QML does no process work of its own (ADR-0018 p. 7), it starts
// rachi-lock-bridge and talks to it over that process's anonymous standard input and output. A
// password goes into the pipe only; the bridge asks the checking child and answers one line: granted,
// denied, paused <seconds> (input is closed for that long) or resumed (it is open again).
Scope {
    id: host

    signal granted
    signal denied
    signal paused(int seconds)
    signal resumed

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

        // Only the exact line "granted" unlocks; a line that is not known is ignored.
        stdout: SplitParser {
            onRead: line => {
                const words = line.split(" ")
                if (line === "granted")
                    host.granted()
                else if (line === "denied")
                    host.denied()
                else if (line === "resumed")
                    host.resumed()
                else if (words.length === 2 && words[0] === "paused" && /^[0-9]+$/.test(words[1]))
                    host.paused(parseInt(words[1], 10))
            }
        }
    }
}
