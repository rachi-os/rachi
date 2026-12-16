import QtQuick
import Quickshell
import Rachi.Shell.Surfaces
import Rachi.Ui

// TEST ENTRY, not the shell: one bar surface per output through `Surfaces.bar`, with a plain rectangle in
// it, and one PROBE line per surface with the size its content got. `RACHI_BAR_EDGE` is "top" or "bottom",
// `RACHI_BAR_RESERVED` the thickness. Run by tools/rachi/tests/shell_surfaces.rs in a headless compositor.
ShellRoot {
    id: root

    readonly property string edge: Quickshell.env("RACHI_BAR_EDGE") || "top"
    readonly property real reserved: Number(Quickshell.env("RACHI_BAR_RESERVED") || 40)

    SurfaceHost {}

    Component {
        id: filling
        Rectangle {
            readonly property string extent: width + "x" + height
            color: "#0B0D10"
            onExtentChanged: if (width > 0 && height > 0) console.log("PROBE bar content " + extent)
        }
    }

    Variants {
        model: Quickshell.screens

        QtObject {
            required property var modelData
            property var surface: null
            // The host registers itself when it is complete, which may be after this object is.
            readonly property bool ready: Surfaces.windowSurfaces

            function place() {
                if (!ready || surface !== null)
                    return
                surface = Surfaces.bar(modelData, root.edge, root.reserved, filling)
                console.log("PROBE bar asked " + modelData.name + " " + root.edge + " " + root.reserved + " " + (surface !== null))
            }

            onReadyChanged: place()
            Component.onCompleted: place()
            Component.onDestruction: if (surface) surface.destroy()
        }
    }
}
