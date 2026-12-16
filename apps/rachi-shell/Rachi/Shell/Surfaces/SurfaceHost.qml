import QtQuick
import Rachi.Ui

// The shell's side of `Rachi.Ui.Surfaces` (05.2, ADR-0040): it registers itself as the host of window
// surfaces and answers a bar request with a layer-shell surface on the asked output, and an island request
// (D-007) with a surface over that output that reserves nothing. `output` is a
// Quickshell screen (an entry of `Quickshell.screens`).
Item {
    id: host

    Component {
        id: barSurface
        BarSurface {}
    }

    Component {
        id: islandSurface
        IslandSurface {}
    }

    function island(output, edge, content) {
        return islandSurface.createObject(host, { screen: output, edge: edge, content: content })
    }

    function bar(output, edge, reserved, content) {
        return barSurface.createObject(host, { screen: output, edge: edge, reserved: reserved, content: content })
    }

    Component.onCompleted: {
        Surfaces.host = host
        Surfaces.windowSurfaces = true
    }
}
