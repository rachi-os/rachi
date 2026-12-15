import QtQuick
import Quickshell
import Quickshell.Io

// The host adapter of the lock: the QML does no process work of its own (ADR-0018 p. 7), it starts
// rachi-lock-bridge and talks to it over that process's anonymous standard input and output. A
// password goes into the pipe only; the bridge asks the checking child and answers one line: granted,
// denied, paused <seconds> (input is closed for that long) or resumed (it is open again). A bridge
// that exits is started again half a second later, unless it ended in order after `granted`.
Scope {
    id: host

    signal granted
    signal denied
    signal paused(int seconds)
    signal resumed

    function check(password) {
        bridge.write("check " + password + "\n")
    }

    // Whether the compositor confirmed the lock. A change is told to the bridge, and a bridge that
    // starts while the session is locked is told so at once.
    property bool locked: false

    // True once a password was granted: the bridge then stops the unit, and one that ends in order
    // is not started again.
    property bool finished: false

    onLockedChanged: bridge.write(locked ? "locked\n" : "unlocked\n")

    Timer {
        id: again

        interval: 500
        onTriggered: bridge.running = true
    }

    Process {
        id: bridge

        command: ["rachi-lock-bridge"]
        running: true
        stdinEnabled: true
        // A bridge that starts has said nothing yet: input is open until it says `paused`, which a
        // bridge inside a pause does first of all. The attempts are counted in its record, not here.
        onStarted: {
            host.resumed()
            if (host.locked)
                bridge.write("locked\n")
            else if (host.finished)
                bridge.write("unlocked\n")
        }
        // A bridge that is gone (killed, or it could not take lock.sock yet) is started again:
        // without one the field has nobody to answer and the person stays locked out. Its exit never
        // unlocks; only the line `granted` does. After `granted` a bridge that ended in order has
        // stopped the unit and none is wanted; one that died before it read `unlocked` has not, so
        // the next one is told `unlocked` and stops the unit in its place. Otherwise the unit would
        // stay active over an open session and the next `rachi lock` could not start it.
        onExited: (exitCode, exitStatus) => {
            if (!host.finished || exitCode !== 0 || exitStatus !== 0)
                again.start()
        }

        // Only the exact line "granted" unlocks; a line that is not known is ignored.
        stdout: SplitParser {
            onRead: line => {
                const words = line.split(" ")
                if (line === "granted") {
                    host.finished = true
                    host.granted()
                }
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
