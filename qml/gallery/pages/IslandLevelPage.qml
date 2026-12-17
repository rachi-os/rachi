pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// Gallery page of `IslandLevel` (D-007): the level of a section of the live island, led by an icon and by a
// name, empty, part way and full, on the black of the island. A press or a drag moves the one touched.
Item {
    id: page

    readonly property real step: 1 / 20
    readonly property int full: 100

    implicitWidth: Theme.component.island.openWidthSide
    implicitHeight: column.implicitHeight + 2 * Theme.component.island.padding

    Rectangle {
        anchors.fill: parent
        color: Theme.color.island.bg
    }

    Column {
        id: column

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Theme.component.island.padding
        spacing: Theme.space.l

        IslandLevel {
            width: parent.width
            icon: "volume-2"
            value: 1 / 2
            step: page.step
            valueText: String(Math.round(value * page.full))
            accessibleName: I18n.t("gallery-island-volume")
            onMoved: next => value = next
        }

        IslandLevel {
            width: parent.width
            label: I18n.t("gallery-island-music")
            value: 0
            step: page.step
            valueText: String(Math.round(value * page.full))
            accessibleName: I18n.t("gallery-island-music")
            onMoved: next => value = next
        }

        IslandLevel {
            width: parent.width
            label: I18n.t("gallery-island-notifications")
            value: 1
            step: page.step
            valueText: String(Math.round(value * page.full))
            accessibleName: I18n.t("gallery-island-notifications")
            onMoved: next => value = next
        }
    }
}
