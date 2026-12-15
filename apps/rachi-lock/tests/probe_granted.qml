import QtQml
import Quickshell

// Run by tools/rachi-lock-bridge/tests/lock_host.rs under Quickshell (offscreen), from a temporary
// directory beside a copy of LockHost.qml: no lock is taken and no window is opened. It does what
// shell.qml does with an answer: the session is locked, one attempt is sent every 200 ms until it is
// granted, and `granted` opens the session (`locked` becomes false).
ShellRoot {
    LockHost {
        id: host

        locked: true
        onGranted: {
            console.log("PROBE granted")
            host.locked = false
        }
    }

    Timer {
        interval: 200
        repeat: true
        running: host.locked
        onTriggered: host.check("attempt")
    }
}
