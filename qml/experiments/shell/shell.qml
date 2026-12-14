import QtQml
import Quickshell
import "snapshot.js" as Snapshot

// Run by apps/rachi-core-qml/tests/shell_socket.rs under Quickshell: the same Probe.qml, filled by the
// fallback adapter. Prints one SNAPSHOT line per load result, quits after the third.
ShellRoot {
    id: root

    property int step: 0

    function report() {
        console.log(Snapshot.take(step, host.error === "", probe))
        step++
        if (step === 3)
            Quickshell.execDetached(["kill", "-TERM", String(Quickshell.processId)])
    }

    ShellHost {
        id: host
        socketPath: Quickshell.env("RACHI_CORE_SOCKET")
        onGenerationChanged: root.report()
    }

    Probe { id: probe }
}
