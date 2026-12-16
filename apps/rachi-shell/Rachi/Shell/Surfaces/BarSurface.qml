import QtQuick
import Quickshell
import Quickshell.Wayland

// One bar surface (layer-shell, layer `top`): along one edge of `screen` over its whole width, `reserved`
// logical pixels thick, with an exclusive zone of the same size so windows keep off it. The surface draws
// nothing itself: `content` fills it. Made by `SurfaceHost.bar`.
PanelWindow {
    id: surface

    property string edge: "top"
    property real reserved: 0
    property Component content: null
    readonly property Item item: holder.item as Item

    color: "transparent"
    implicitHeight: reserved
    exclusionMode: ExclusionMode.Normal
    exclusiveZone: reserved
    WlrLayershell.layer: WlrLayer.Top
    WlrLayershell.namespace: "rachi-bar"
    anchors {
        top: surface.edge !== "bottom"
        bottom: surface.edge === "bottom"
        left: true
        right: true
    }

    Loader {
        id: holder
        anchors.fill: parent
        sourceComponent: surface.content
    }
}
