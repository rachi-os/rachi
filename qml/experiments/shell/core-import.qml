import QtQml
import Quickshell
import Rachi.Core

// Part 3 (a): Quickshell imports the dynamic Rachi.Core plugin and calls into Rust.
ShellRoot {
    Probe {
        id: probe
        onBumped: value => {
            console.log("CORE_IMPORT bumped " + value)
            Quickshell.execDetached(["kill", "-TERM", String(Quickshell.processId)])
        }
        Component.onCompleted: {
            probe.value = 41
            probe.bump(1)
        }
    }
}
