import QtQml
import Quickshell
import Rachi.Shell.Sources

// Run by tools/rachi/tests/shell_bluetooth.rs under Quickshell (offscreen): the Bluetooth source of the shell
// over the system bus the test gives, where a fake bluez stands. One PROBE line per change of what the
// source says (available, enabled, how many devices are connected) and one per device it says has just been
// connected (name, kind, the charge of its battery or -1). Opens no window.
ShellRoot {
    id: root

    BluetoothSource {
        id: bluetooth
        onJoined: (name, kind, charge) => console.log("PROBE joined " + name + "|" + kind + "|" + charge)
    }

    readonly property string said: [bluetooth.available, bluetooth.enabled, bluetooth.connected].join("|")

    onSaidChanged: console.log("PROBE bluetooth " + said)
    Component.onCompleted: console.log("PROBE bluetooth " + said)
}
