import QtQuick
import Rachi.Ui

// The bar of one output (05.10 "a bar on every monitor"): asks `Rachi.Ui.Surfaces` for a bar surface on
// `output` once a host of window surfaces exists, with the edge and the thickness the look gives, and puts
// a `ShellBar` into it. When the look changes the surface is asked again; when this object goes (the output
// was unplugged) its surface goes with it. `output` is the host's own object for a screen; its `name` is the
// connector, which chooses the workspaces shown.
Item {
    id: place

    property var output: null
    property var sources: null
    property string preset: "islands"
    property string density: "m"
    property string position: "top"
    // Set while what the look depends on is not known yet (the theme, the settings): nothing is asked.
    property bool hold: false
    property var surface: null
    readonly property bool ready: Surfaces.windowSurfaces && output !== null && !hold
    // What is asked of the host; a change of it is a new request.
    readonly property string request: ready ? measure.edge + " " + measure.thickness : ""

    // The request the surface in place was made for.
    property string placed

    function put() {
        if (place.request === place.placed)
            return
        place.placed = place.request
        if (place.surface !== null)
            place.surface.destroy()
        place.surface = place.ready ? Surfaces.bar(place.output, measure.edge, measure.thickness, content) : null
    }

    visible: false
    onRequestChanged: place.put()
    Component.onDestruction: if (place.surface !== null) place.surface.destroy()

    // Never shown and without sources: it only says how thick a bar of this look is.
    ShellBar {
        id: measure
        preset: place.preset
        density: place.density
        position: place.position
    }

    Component {
        id: content

        ShellBar {
            // The host takes the screen away before this object when an output is unplugged.
            output: place.output !== null ? place.output.name : ""
            sources: place.sources
            preset: place.preset
            density: place.density
            position: place.position
        }
    }
}
