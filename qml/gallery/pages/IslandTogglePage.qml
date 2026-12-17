pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// Gallery page of `IslandToggle` (D-007): the switch of a section of the live island, off and on, on the black
// of the island. A press turns the one pressed, as its owner would.
Item {
    id: page

    implicitWidth: Theme.component.island.openWidthSide
    implicitHeight: row.implicitHeight + 2 * Theme.component.island.padding

    Rectangle {
        anchors.fill: parent
        color: Theme.color.island.bg
    }

    Row {
        id: row

        anchors.left: parent.left
        anchors.top: parent.top
        anchors.margins: Theme.component.island.padding
        spacing: Theme.space.xs

        IslandToggle {
            icon: "sliders-horizontal"
            label: I18n.t("gallery-island-controls")
            accessibleName: I18n.t("gallery-island-controls")
            onToggled: checked = !checked
        }

        IslandToggle {
            icon: "volume-2"
            label: I18n.t("gallery-island-volume")
            accessibleName: I18n.t("gallery-island-volume")
            checked: true
            onToggled: checked = !checked
        }

        IslandToggle {
            icon: "bell"
            label: I18n.t("gallery-island-notifications")
            accessibleName: I18n.t("gallery-island-notifications")
            onToggled: checked = !checked
        }
    }
}
