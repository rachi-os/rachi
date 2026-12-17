import QtQuick

// D-007: a switch of a section of the live island: a round face with an icon and a text under it. It is on
// (`checked`: the white face) or off (the raised face). It keeps no state: a press, Return or Space says
// `toggled()`, and whoever owns the thing changes `checked`. The text on the black of the island is the
// secondary role; nothing muted stands on the raised face.
Item {
    id: toggle

    property string icon
    property string label
    property bool checked: false
    property string accessibleName

    signal toggled()

    implicitWidth: Theme.component.island.tileHeight
    implicitHeight: face.height + Theme.space.s + caption.implicitHeight
    activeFocusOnTab: true

    Accessible.role: Accessible.Button
    Accessible.name: accessibleName
    Accessible.checkable: true
    Accessible.checked: checked
    Accessible.onPressAction: toggled()
    Accessible.onToggleAction: toggled()
    Keys.onReturnPressed: toggled()
    Keys.onSpacePressed: toggled()

    Rectangle {
        id: face

        objectName: "face"
        anchors.horizontalCenter: parent.horizontalCenter
        width: Theme.component.island.buttonSize
        height: Theme.component.island.buttonSize
        radius: height >> 1
        color: toggle.checked ? Theme.color.island.selected
            : hover.hovered ? Theme.color.island.hover : Theme.color.island.raised
        border.width: toggle.activeFocus ? Theme.component.barPanel.border.width + Theme.component.barPanel.border.width : 0
        border.color: Theme.color.island.focus

        Icon {
            objectName: "glyph"
            anchors.centerIn: parent
            name: toggle.icon
            size: Icon.M
            color: toggle.checked ? Theme.color.island.selectedText : Theme.color.island.primary
        }
    }

    Text {
        id: caption

        objectName: "label"
        anchors.top: face.bottom
        anchors.topMargin: Theme.space.s
        anchors.left: parent.left
        anchors.right: parent.right
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        text: toggle.label
        color: Theme.color.island.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.bodyS
        font.weight: Math.max(1, Theme.type.weight.medium)
    }

    HoverHandler { id: hover }

    MouseArea {
        anchors.fill: parent
        onClicked: toggle.toggled()
    }
}
