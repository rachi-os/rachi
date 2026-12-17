import QtQml
import Quickshell.Networking

// The network source of the bar: the devices of NetworkManager as Quickshell reads them (22.5: the network
// is NetworkManager; no service of ours stands between). `kind` is `wired` while a cable device is connected,
// else `wifi` while a Wi-Fi device is, else `none`; `name` is the Wi-Fi network in use. Without
// NetworkManager the source is not available. The devices announce their changes; nothing is polled.
// `radios` is the number of Wi-Fi devices, `wifi` whether Wi-Fi is switched on, `setWifi(on)` asks
// NetworkManager to switch it.
QtObject {
    id: source

    property int wired: 0
    property int wireless: 0
    property int radios: 0
    readonly property bool wifi: available && Networking.wifiEnabled

    function setWifi(on) {
        if (available)
            Networking.wifiEnabled = on === true
    }
    property string name
    readonly property bool available: Networking.backend !== NetworkBackendType.None
    readonly property string kind: wired > 0 ? "wired" : wireless > 0 ? "wifi" : "none"

    function count(type, by) {
        if (type === DeviceType.Wired)
            source.wired += by
        else if (type === DeviceType.Wifi)
            source.wireless += by
    }

    property Instantiator devices: Instantiator {
        model: Networking.devices
        delegate: QtObject {
            id: device
            required property var modelData
            readonly property bool connected: modelData.connected
            property bool counted: false

            function follow() {
                if (connected === counted)
                    return
                counted = connected
                source.count(modelData.type, connected ? 1 : -1)
            }

            onConnectedChanged: follow()
            readonly property bool radio: modelData.type === DeviceType.Wifi

            Component.onCompleted: {
                follow()
                if (radio)
                    source.radios += 1
            }
            Component.onDestruction: {
                if (counted)
                    source.count(modelData.type, -1)
                if (radio)
                    source.radios -= 1
            }

            // The name of the network a Wi-Fi device is on.
            property Instantiator networks: Instantiator {
                model: device.modelData.type === DeviceType.Wifi ? device.modelData.networks : []
                delegate: QtObject {
                    required property var modelData
                    readonly property bool connected: modelData.connected

                    function follow() {
                        if (connected)
                            source.name = modelData.name
                        else if (source.name === modelData.name)
                            source.name = ""
                    }

                    onConnectedChanged: follow()
                    Component.onCompleted: follow()
                }
            }
        }
    }
}
