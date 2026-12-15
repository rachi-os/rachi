import QtQuick
import Rachi.Ui

// Throw-away probe: reads the three singletons through nested items.
Item {
    property alias nestedBase: leaf.color
    property alias nestedSpace: leaf.width
    property string label: I18n.t("hello", { name: "Rachi" })
    property string scheme: Theme.ui.scheme
    property bool windowSurfaces: Surfaces.windowSurfaces

    Item {
        Item {
            Rectangle {
                id: leaf
                color: Theme.color.bg.base
                width: Theme.space.m
                height: Theme.component.barPanel.height.m
            }
        }
    }
}
