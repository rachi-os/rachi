import QtQml
import Quickshell

// Run by tools/rachi-lock-bridge/tests/lock_host.rs under Quickshell (offscreen), from a temporary
// directory beside a copy of LockHost.qml: no lock is taken and no window is opened. It says the
// session is locked, sends an attempt every 200 ms and prints one `PROBE` line per answer.
ShellRoot {
    LockHost {
        id: host

        locked: true
        onGranted: console.log("PROBE granted")
        onDenied: console.log("PROBE denied")
        onPaused: seconds => console.log("PROBE paused " + seconds)
        onResumed: console.log("PROBE resumed")
    }

    Timer {
        interval: 200
        repeat: true
        running: true
        onTriggered: host.check("attempt")
    }
}
