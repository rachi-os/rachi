import QtQuick
import QtQuick.Controls
import Quickshell
import Quickshell.Wayland

// PLACEHOLDER of the lock screen: a plain surface and one password field, no styling. The real design
// comes with the owner (M9 T64). The lock is requested at start: a restart after a crash locks again.
ShellRoot {
    id: root

    // True from the line `paused` to the line `resumed`; the bridge decides both. `secondsLeft` is
    // only for showing: it is counted down here from the number the bridge sent.
    property bool paused: false
    property int secondsLeft: 0

    LockHost {
        id: host

        onGranted: lock.locked = false
        onPaused: seconds => {
            root.secondsLeft = seconds
            root.paused = true
        }
        onResumed: {
            root.paused = false
            root.secondsLeft = 0
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: root.paused && root.secondsLeft > 0
        onTriggered: root.secondsLeft -= 1
    }

    WlSessionLock {
        id: lock

        locked: true

        // `secure` is true once the compositor confirmed the lock (ext-session-lock-v1 `locked`).
        onSecureChanged: host.report(secure ? "locked" : "unlocked")

        WlSessionLockSurface {
            // The surface is made once per output, so its field is not visible from the root by id.
            Connections {
                function onDenied() {
                    field.forceActiveFocus()
                }

                function onResumed() {
                    field.forceActiveFocus()
                }

                target: host
            }

            TextField {
                id: field

                anchors.centerIn: parent
                echoMode: TextInput.Password
                enabled: !root.paused
                focus: true
                onAccepted: {
                    host.check(text)
                    clear()
                }
            }

            Text {
                anchors.horizontalCenter: field.horizontalCenter
                anchors.top: field.bottom
                text: "Too many wrong passwords. Try again in " + Math.floor(root.secondsLeft / 60) + ":" + String(root.secondsLeft % 60).padStart(2, "0")
                visible: root.paused
            }
        }
    }
}
