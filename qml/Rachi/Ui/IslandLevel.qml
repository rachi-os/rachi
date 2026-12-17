pragma ComponentBehavior: Bound
import QtQuick

// D-007: a level of a section of the live island, in one row: an icon or a name (`label`, in a column of one
// width so that rows line up), the track, and the value as text (`valueText`, already formatted). `value` is
// 0 at the start of the track and 1 at its end; more than 1 fills the track and no more. It keeps no state:
// a press or a drag on the row says `moved(value)` for the place under the pointer, the arrow keys for a
// `step` less or more, and whoever owns the thing changes `value`. Mirrored, the track fills from the other end.
Item {
    id: level

    property string icon
    property string label
    property real value: 0
    property real step: 0
    property string valueText
    property string accessibleName

    signal moved(real value)

    readonly property real share: Math.max(0, Math.min(1, value))
    readonly property bool mirrored: LayoutMirroring.enabled

    // The value for a place across the row, in its own coordinates.
    function at(across) {
        const along = (across - track.mapToItem(level, 0, 0).x) / track.width
        return Math.max(0, Math.min(1, mirrored ? 1 - along : along))
    }

    implicitHeight: Theme.component.island.closeSize + Theme.space.s
    activeFocusOnTab: true

    Accessible.role: Accessible.Slider
    Accessible.name: accessibleName
    Accessible.description: valueText
    Keys.onRightPressed: moved(Math.min(1, share + (mirrored ? -step : step)))
    Keys.onLeftPressed: moved(Math.max(0, share - (mirrored ? -step : step)))

    Loader {
        id: lead

        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        sourceComponent: level.label !== "" ? name : glyph
    }

    Component {
        id: glyph

        Icon {
            name: level.icon
            size: Icon.M
            color: Theme.color.island.secondary
        }
    }

    Component {
        id: name

        Text {
            objectName: "name"
            width: Theme.component.island.tileHeight
            horizontalAlignment: Text.AlignLeft
            elide: Text.ElideRight
            text: level.label
            color: Theme.color.island.primary
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.body
            font.weight: Math.max(1, Theme.type.weight.regular)
        }
    }

    Rectangle {
        id: track

        objectName: "track"
        anchors.left: lead.right
        anchors.leftMargin: Theme.space.l
        anchors.right: number.left
        anchors.rightMargin: Theme.space.l
        anchors.verticalCenter: parent.verticalCenter
        height: Theme.space.s
        radius: height >> 1
        color: Theme.color.island.line
        border.width: level.activeFocus ? Theme.component.barPanel.border.width : 0
        border.color: Theme.color.island.focus

        Rectangle {
            objectName: "fill"
            anchors.left: parent.left
            width: Math.round(parent.width * level.share)
            height: parent.height
            radius: parent.radius
            color: Theme.color.island.primary
        }
    }

    Text {
        id: number

        objectName: "value"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        // A column of one width, whatever the digits are.
        width: Theme.component.island.buttonSize
        horizontalAlignment: Text.AlignRight
        text: level.valueText
        color: Theme.color.island.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.body
        font.weight: Math.max(1, Theme.type.weight.regular)
        font.features: { "tnum": 1 }
    }

    MouseArea {
        anchors.fill: parent
        onPressed: mouse => level.moved(level.at(mouse.x))
        onPositionChanged: mouse => { if (pressed) level.moved(level.at(mouse.x)) }
    }
}
