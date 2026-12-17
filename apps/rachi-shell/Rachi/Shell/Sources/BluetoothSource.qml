import QtQml
import Quickshell.Bluetooth

// The Bluetooth source of the shell: the default adapter of bluez as Quickshell reads it (22.5: Bluetooth is
// bluez; no service of ours stands between). `enabled` is whether the adapter is switched on, `set(on)` asks
// bluez to switch it. A machine without an adapter, or without bluez, has a source that is not available.
// The adapter announces its changes; nothing is polled.
QtObject {
    id: source

    readonly property var adapter: Bluetooth.defaultAdapter
    readonly property bool available: adapter !== null
    readonly property bool enabled: available && adapter.enabled

    function set(on) {
        if (available)
            adapter.enabled = on === true
    }
}
