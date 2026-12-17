import QtQuick
import Rachi.Ui

// D-007: the section "controls" of the end island. What it shows comes from the sources of the bar
// (`sources`): the Wi-Fi switch with the name of the network in use (`network`: NetworkManager), the
// Bluetooth switch (`bluetooth`: bluez), do not disturb (`notify`: `rachi-notifyd`) and the general volume
// (`volume`: PipeWire). A control is there only while its source has the thing: no Wi-Fi device, no adapter,
// no notification daemon or no output leaves it out, and with none of them one line says so. A press asks
// the source (`setWifi`, `set`); the control changes when the source does. The night light, a screenshot,
// the settings and the brightness have no source in the shell yet and are not here.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var network: live(has ? sources.network : null)
    readonly property var bluetooth: live(has ? sources.bluetooth : null)
    readonly property var volume: live(has ? sources.volume : null)
    readonly property var notify: live(has ? sources.notify : null)
    readonly property bool wifiShown: network !== null && network.radios > 0
    readonly property bool volumeShown: volume !== null && Number.isFinite(volume.percent)
    readonly property bool switches: wifiShown || bluetooth !== null || notify !== null
    readonly property bool nothing: !switches && !volumeShown

    // The source when it has something to show, else null.
    function live(source) {
        return source !== null && source !== undefined && typeof source === "object" && source.available === true ? source : null
    }

    function whole(percent) {
        return Number(Math.round(percent)).toLocaleString(Qt.locale(I18n.language), "f", 0)
    }

    implicitHeight: nothing ? empty.implicitHeight : rows.implicitHeight

    Column {
        id: rows

        anchors.left: parent.left
        anchors.right: parent.right
        spacing: Theme.space.m
        visible: !section.nothing

        Row {
            // From the leading edge, which is the other one when mirrored.
            anchors.left: parent.left
            visible: section.switches
            spacing: Theme.space.xs

            IslandToggle {
                objectName: "wifi"
                visible: section.wifiShown
                icon: checked ? "wifi" : "wifi-off"
                checked: section.wifiShown && section.network.wifi === true
                label: section.wifiShown && checked && section.network.name !== "" ? section.network.name : I18n.t("island-wifi")
                accessibleName: section.wifiShown && checked && section.network.name !== ""
                    ? I18n.t("island-wifi-on-name", { network: section.network.name }) : I18n.t("island-wifi")
                onToggled: section.network.setWifi(!checked)
            }

            IslandToggle {
                objectName: "bluetooth"
                visible: section.bluetooth !== null
                icon: "bluetooth"
                checked: section.bluetooth !== null && section.bluetooth.enabled === true
                label: I18n.t("island-bluetooth")
                accessibleName: I18n.t("island-bluetooth")
                onToggled: section.bluetooth.set(!checked)
            }

            IslandToggle {
                objectName: "dnd"
                visible: section.notify !== null
                icon: "moon"
                checked: section.notify !== null && section.notify.dnd === true
                label: I18n.t("island-dnd")
                accessibleName: I18n.t("island-dnd-name")
                onToggled: section.notify.set(!checked)
            }
        }

        IslandLevel {
            objectName: "volume"
            anchors.left: parent.left
            anchors.right: parent.right
            visible: section.volumeShown
            icon: section.volumeShown && section.volume.muted === true ? "volume-x" : "volume-2"
            value: section.volumeShown ? section.volume.percent / section.full : 0
            step: section.step
            valueText: I18n.t("bar-percent", { percent: section.whole(section.volumeShown ? section.volume.percent : 0) })
            accessibleName: I18n.t("island-volume-name")
            onMoved: value => section.volume.set(value * section.full)
        }
    }

    // A percent is a hundredth, and an arrow key moves a level by five of them.
    readonly property real full: 100
    readonly property real step: 0.05

    Text {
        id: empty

        objectName: "empty"
        anchors.left: parent.left
        anchors.right: parent.right
        visible: section.nothing
        wrapMode: Text.WordWrap
        horizontalAlignment: Text.AlignLeft
        text: I18n.t("island-controls-empty")
        color: Theme.color.island.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.body
        font.weight: Math.max(1, Theme.type.weight.regular)
    }
}
