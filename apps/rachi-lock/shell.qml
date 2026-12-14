import QtQuick
import QtQuick.Controls
import Quickshell
import Quickshell.Wayland

// PLACEHOLDER of the lock screen: a plain surface and one password field, no styling. The real design
// comes with the owner (M9 T64). The lock is requested at start: a restart after a crash locks again.
ShellRoot {
    LockHost {
        id: host

        onGranted: lock.locked = false
        onDenied: field.forceActiveFocus()
    }

    WlSessionLock {
        id: lock

        locked: true

        // `secure` is true once the compositor confirmed the lock (ext-session-lock-v1 `locked`).
        onSecureChanged: host.report(secure ? "locked" : "unlocked")

        WlSessionLockSurface {
            TextField {
                id: field

                anchors.centerIn: parent
                echoMode: TextInput.Password
                focus: true
                onAccepted: {
                    host.check(text)
                    clear()
                }
            }
        }
    }
}
