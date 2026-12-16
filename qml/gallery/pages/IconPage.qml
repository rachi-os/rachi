pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// Gallery page of `Icon` (24.28): every icon of the set at the three sizes, the tones, a directional pair
// and a name the set does not have.
Item {
    id: page

    readonly property var names: ["wifi", "volume-2", "battery-medium", "bell", "bot", "pause", "mic", "chevron-right", "arrow-left", "square-dashed"]

    implicitWidth: 480
    implicitHeight: column.implicitHeight + 2 * Theme.space.xl

    Rectangle {
        anchors.fill: parent
        color: Theme.color.bg.base
    }

    Column {
        id: column
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.margins: Theme.space.xl
        spacing: Theme.space.xl

        Repeater {
            model: [Icon.S, Icon.M, Icon.L]
            Row {
                id: line
                required property int modelData
                spacing: Theme.space.l
                Repeater {
                    model: page.names
                    Icon { required property string modelData; name: modelData; size: line.modelData }
                }
            }
        }

        Row {
            spacing: Theme.space.l
            Icon { name: "bell"; color: Theme.color.fg.secondary }
            Icon { name: "bell"; tone: Icon.Muted }
            Icon { name: "bell"; tone: Icon.Accent }
            Icon { name: "mic"; tone: Icon.Danger }
        }

        Row {
            spacing: Theme.space.l
            Icon { name: "chevron-right" }
            Icon { name: "arrow-left" }
            Icon { name: "chevron-right"; mirror: Icon.Off }
            Icon { name: "bell"; mirror: Icon.On }
            Icon { name: "not-in-the-set" }
        }
    }
}
