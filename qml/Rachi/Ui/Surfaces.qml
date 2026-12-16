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

    // The surface an island of the bar opens in (D-007): over the whole of `output`, above the windows, with
    // nothing reserved, so no window moves. `edge` is the edge the bar is on. `content` is created inside it,
    // as large as the surface, with the same origin as the bar's surface at the top edge and the same lower
    // edge at the bottom. Input reaches the surface only inside the items the content lists in `shapes`;
    // everything else goes to what lies under. The keyboard is taken on demand while the surface exists.
    // Answers the surface (`item`, `destroy()`), or null when the host has no window surfaces.
    function island(output, edge, content) {
        return host ? host.island(output, edge, content) : null
    }
}
