pragma ComponentBehavior: Bound
import QtQml
import Quickshell.Bluetooth

// The Bluetooth source of the shell: the default adapter of bluez as Quickshell reads it (22.5: Bluetooth is
// bluez; no service of ours stands between). `enabled` is whether the adapter is switched on, `set(on)` asks
// bluez to switch it. A machine without an adapter, or without bluez, has a source that is not available.
// `connected` is how many devices of the adapter are connected now; `joined(name, kind, charge)` is said each
// time one becomes connected: its name, what it is by the icon bluez names for it (`headphones` for anything
// that sounds, `keyboard`, `mouse`, else `generic`) and the charge of its battery in percent, -1 when it
// tells none. A device that was connected when the source first saw it is counted and not said: what bluez
// says of a device arrives a moment after the device itself, so a watcher listens only once the device has
// its address and that reading has settled (`armed`). The adapter and the devices announce their changes;
// nothing is polled.
QtObject {
    id: source

    readonly property var adapter: Bluetooth.defaultAdapter
    readonly property bool available: adapter !== null
    readonly property bool enabled: available && adapter.enabled
    property int connected: 0

    signal joined(string name, string kind, int charge)

    function set(on) {
        if (available)
            adapter.enabled = on === true
    }

    function kindOf(icon) {
        const named = typeof icon === "string" ? icon : ""
        if (named.indexOf("audio-") === 0)
            return "headphones"
        return named === "input-keyboard" ? "keyboard" : named === "input-mouse" ? "mouse" : "generic"
    }

    // One watcher per device of the adapter, made and dropped with it.
    property Instantiator devices: Instantiator {
        model: source.available ? source.adapter.devices : null

        delegate: QtObject {
            id: watcher

            required property var modelData
            readonly property bool on: modelData !== null && modelData.connected === true
            // Counted in `connected`, so that what is taken away is what was added.
            property bool counted: false
            readonly property bool known: modelData !== null && typeof modelData.address === "string" && modelData.address !== ""
            property bool armed: false

            function arm() {
                armed = known
            }

            onKnownChanged: Qt.callLater(watcher.arm)

            function count() {
                if (on === counted)
                    return
                counted = on
                source.connected += on ? 1 : -1
            }

            onOnChanged: {
                count()
                if (on && armed)
                    source.joined(modelData.name, source.kindOf(modelData.icon),
                        modelData.batteryAvailable ? Math.round(modelData.battery * 100) : -1)
            }
            Component.onCompleted: {
                count()
                Qt.callLater(watcher.arm)
            }
            Component.onDestruction: {
                if (counted)
                    source.connected -= 1
            }
        }
    }
}
