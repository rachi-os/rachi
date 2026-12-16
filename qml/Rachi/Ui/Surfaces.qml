pragma Singleton
import QtQuick

// Interface (05.2, ADR-0040): surfaces a component or a shell asks its host for; nobody creates a Window
// itself. The host that has window surfaces (the shell: layer-shell) sets `host` and `windowSurfaces`; an
// application leaves both, and every request for a window surface answers null.
QtObject {
    property bool windowSurfaces: false
    // The host's implementation: an object with the functions below that are not answered here.
    property var host: null

    // Placeholder (05.2 open question 2): an in-window overlay for an anchor item.
    function overlay(anchor, content) {
        return null
    }

    // A bar on one output: a surface along `edge` ("top" or "bottom") over the whole width, `reserved` logical
    // pixels thick, and that much of the output is kept free of windows. `content` is created inside it, as
    // large as the surface. Answers the surface (`item` is the created content, `destroy()` takes the bar
    // away), or null when the host has no window surfaces. `output` is the host's own object for a screen.
    function bar(output, edge, reserved, content) {
        return host ? host.bar(output, edge, reserved, content) : null
    }
}
