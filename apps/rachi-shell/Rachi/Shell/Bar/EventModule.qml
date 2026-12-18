import QtQuick
import Rachi.Ui

// An event on the resting face of the central island (D-007, the event states of the mockup): its icon,
// then a level with its value (volume), or a name and what happened to it. `event` is the one to show (see
// `IslandEvents`); with none the module has no width and takes no place. It is the first to keep its place
// when the island is narrow. The value stands in a column of one width, whatever its digits are. It comes
// in with a short fade unless motion is reduced or effects are off.
Item {
    id: module

    property var event: null
    property int barPriority: 10
    property real textSize: Theme.type.size.body
    property BarInks inks: BarInks {}
    readonly property bool shown: event !== null && typeof event === "object"
    readonly property bool levelled: shown && Number.isFinite(event.level) && event.level >= 0
    readonly property bool animated: Theme.ui.motion === "normal" && Theme.ui.effects !== "none"
    readonly property color ink: shown && event.alarm === true ? inks.danger : inks.primary

    function text(name) {
        return module.shown && typeof module.event[name] === "string" ? module.event[name] : ""
    }

    implicitWidth: row.implicitWidth
    implicitHeight: row.implicitHeight
    width: shown ? implicitWidth : 0
    height: implicitHeight
    visible: shown
    opacity: shown ? 1 : 0

    Accessible.role: Accessible.AlertMessage
    Accessible.name: text("name")

    Behavior on opacity {
        enabled: module.animated && module.shown
        NumberAnimation {
            duration: Theme.motion.duration.fast
            easing.type: Easing.OutCubic
        }
    }

    Row {
        id: row
        spacing: Theme.space.m

        Icon {
            anchors.verticalCenter: parent.verticalCenter
            name: module.text("icon")
            size: Icon.S
            color: module.ink
        }

        Rectangle {
            objectName: "track"
            anchors.verticalCenter: parent.verticalCenter
            visible: module.levelled
            // 110 px in the mockup.
            width: Theme.component.island.tileHeight + Theme.component.island.closeSize
            height: Theme.space.s
            radius: height >> 1
            color: Theme.color.island.line

            Rectangle {
                objectName: "fill"
                anchors.left: parent.left
                width: module.levelled ? Math.round(parent.width * Math.min(100, module.event.level) / 100) : 0
                height: parent.height
                radius: parent.radius
                color: Theme.color.island.primary
            }
        }

        Text {
            objectName: "number"
            anchors.verticalCenter: parent.verticalCenter
            visible: module.levelled
            width: Theme.component.island.buttonSize
            horizontalAlignment: Text.AlignLeft
            text: module.text("number")
            color: module.inks.secondary
            font.family: Theme.type.family.sans
            font.pixelSize: module.textSize
            font.weight: Math.max(1, Theme.type.weight.regular)
            font.features: { "tnum": 1 }
        }

        Text {
            objectName: "title"
            anchors.verticalCenter: parent.verticalCenter
            visible: !module.levelled && text !== ""
            text: module.text("title")
            color: module.ink
            font.family: Theme.type.family.sans
            font.pixelSize: module.textSize
            font.weight: Math.max(1, Theme.type.weight.medium)
        }

        Text {
            objectName: "detail"
            anchors.verticalCenter: parent.verticalCenter
            visible: !module.levelled && text !== ""
            text: module.text("detail")
            color: module.inks.muted
            font.family: Theme.type.family.sans
            font.pixelSize: module.textSize
            font.weight: Math.max(1, Theme.type.weight.regular)
            font.features: { "tnum": 1 }
        }
    }
}
