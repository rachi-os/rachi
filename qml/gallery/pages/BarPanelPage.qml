import QtQuick
import Rachi.Ui

// Gallery page of `BarPanel` (24.22): the three shapes over a backdrop that stands for the wallpaper, at rest
// and busy, the sizes, the bottom placement, a width too small for everything, and the refused vertical bar.
// `backdrop` is the wallpaper stand-in: white and black bound any wallpaper (D-005), dusk is the mockup's.
Item {
    id: page

    property string backdrop: "dusk"
    property bool busy: true
    readonly property alias bars: column

    implicitWidth: 1280
    implicitHeight: column.implicitHeight + 2 * Theme.space.xl

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: page.backdrop === "white" ? "#FFFFFF" : page.backdrop === "black" ? "#000000" : "#2F4468" }
            GradientStop { position: 1; color: page.backdrop === "white" ? "#FFFFFF" : page.backdrop === "black" ? "#000000" : "#D98C73" }
        }
    }

    Column {
        id: column
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.topMargin: Theme.space.xl
        spacing: Theme.space.xl

        BarDemo { width: parent.width; kind: BarPanel.Islands; busy: page.busy }
        BarDemo { width: parent.width; kind: BarPanel.Islands; busy: false }
        BarDemo { width: parent.width; kind: BarPanel.Floating; busy: page.busy }
        BarDemo { width: parent.width; kind: BarPanel.Fixed; busy: page.busy }
        BarDemo { width: parent.width; kind: BarPanel.Islands; size: BarPanel.S; busy: page.busy }
        BarDemo { width: parent.width; kind: BarPanel.Islands; size: BarPanel.L; busy: page.busy }
        BarDemo { width: parent.width; kind: BarPanel.Floating; placement: BarPanel.Bottom; busy: false }
        BarDemo { width: parent.width * 0.5; kind: BarPanel.Islands; busy: page.busy }
        BarDemo { width: parent.width * 0.3; kind: BarPanel.Fixed; busy: page.busy }
        BarDemo { width: parent.width; kind: BarPanel.Floating; orientation: BarPanel.Vertical }
    }
}
