import QtQml
import Quickshell
import Rachi.Shell.Ipc

// Run by crates/rachi-ipc/tests/shell_adapter.rs under Quickshell (offscreen): prints one line per thing the
// adapter reports, and the test reads them. No window is opened.
ShellRoot {
    IpcClient {
        path: Quickshell.env("RACHI_SHELL_SOCKET")
        topics: ["probe.level"]
        onStateReceived: state => console.log("PROBE state " + JSON.stringify(state))
        onEventReceived: (topic, data) => console.log("PROBE event " + topic + " " + JSON.stringify(data))
        onReadyChanged: console.log("PROBE ready " + ready)
        onAttemptsChanged: console.log("PROBE attempt " + attempts)
    }
}
