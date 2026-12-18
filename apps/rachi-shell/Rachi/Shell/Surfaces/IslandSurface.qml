import QtQuick
import Quickshell
import Quickshell.Wayland

// The surface an island of the bar opens in (D-007; layer-shell, layer `top`, made after the bar so it lies
// over it): the whole of `screen`, nothing reserved and the zones of others ignored, so its origin is the
// output's and no window moves. Input reaches it only inside the items its content lists in `shapes`; the
// rest of the output goes to what lies under. The keyboard is taken on demand, so Escape reaches the island
// while it has the focus and a press on a window takes the focus back. Made by `SurfaceHost.island`.
PanelWindow {
    id: surface

    property string edge: "top"
    property Component content: null
    readonly property Item item: holder.item as Item
    readonly property var shapes: item !== null && item.shapes !== undefined ? item.shapes : []

    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.layer: WlrLayer.Top
    WlrLayershell.namespace: "rachi-island"
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.OnDemand
    anchors {
        top: true
        bottom: true
        left: true
        right: true
    }
    mask: Region {
        item: surface.shapes.length > 0 ? surface.shapes[0] : null

        // The column of round buttons beside the island, when it has one.
        Region {
            item: surface.shapes.length > 1 ? surface.shapes[1] : null
        }

        // The round button under the central island.
        Region {
            item: surface.shapes.length > 2 ? surface.shapes[2] : null
        }

        // The second column, at the other side of an island that is the only one of the bar.
        Region {
            item: surface.shapes.length > 3 ? surface.shapes[3] : null
        }
    }

    Loader {
        id: holder
        anchors.fill: parent
        sourceComponent: surface.content
    }
}
