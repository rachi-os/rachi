import QtQml
import Quickshell.Io

// The host adapter of the shell to the settings of the bar (05.10). It runs `command` (`rachi bar show --json`)
// once at start; the Rust side lays the user's layer over the defaults and knows where the daemons serve. This
// file reads no file and holds no path: it keeps the look (`preset`, `density` for `bar.size`, `position`,
// `islands`, `notifications`, `background`, `opacity`), the lanes `rachi bar module` arranged (`lanes`, and `monitors` for the
// outputs that have an override of their own; `lanesFor(output)` is the one to draw) and the sockets of the
// sources. Lanes that are not three lists are no lanes: the bar then keeps its own order. An answer that cannot be used (no `rachi`, a refusal) leaves the defaults of
// 05.10 and no socket, and is said once; `answered` turns true either way, so the bar is never waited for
// longer than the command runs. A change of the settings while the shell runs is not followed yet (M9 T60).
QtObject {
    id: host

    property var command: []
    property string preset: "islands"
    property string density: "m"
    property string position: "top"
    property string islands: "small"
    // `bar.notifications` (T63): "center", "island" or "cards".
    property string notifications: "center"
    property string background: "clear"
    // Negative: the theme's own.
    property real opacity: -1
    property var lanes: null
    property var monitors: ({})
    property var sockets: ({})
    property bool answered: false
    property string error: ""

    signal loaded()
    signal refused(string message)

    function usable(lanes) {
        const whole = lanes && Array.isArray(lanes.start) && Array.isArray(lanes.center) && Array.isArray(lanes.end)
        return whole ? lanes : null
    }

    // The lanes of `output`: its own override when it has one, else those of the main bar.
    function lanesFor(output) {
        const own = host.usable(host.monitors[output])
        return own !== null ? own : host.lanes
    }

    function look(found) {
        host.preset = found.preset
        host.density = found.size
        host.position = found.position
        host.islands = found.islands === "one" ? "one" : "small"
        host.notifications = found.notifications === "island" || found.notifications === "cards" ? found.notifications : "center"
        host.background = found.background === "opaque" ? "opaque" : "clear"
        host.opacity = typeof found.opacity === "number" ? found.opacity : -1
    }

    function accept(report) {
        host.look(report.resolved.look)
        host.lanes = host.usable(report.resolved.lanes)
        host.monitors = report.monitors && typeof report.monitors === "object" ? report.monitors : ({})
        host.sockets = report.sources
        host.error = ""
        host.loaded()
    }

    function refuse(message) {
        host.error = message
        console.error("rachi-shell: the bar keeps its defaults: " + message)
        host.refused(message)
    }

    function finished(text) {
        let report = null
        try {
            report = JSON.parse(text)
        } catch (cause) {
            report = { error: { message: "the bar command gave no answer: " + String(cause) } }
        }
        if (report.data !== undefined)
            report = report.data
        if (report.error || !report.resolved || !report.sources)
            host.refuse(report.error ? report.error.message : "the bar command gave no bar")
        else
            host.accept(report)
        host.answered = true
    }

    property Process runner: Process {
        stdout: StdioCollector {
            onStreamFinished: host.finished(text)
        }
    }

    Component.onCompleted: runner.exec(host.command)
}
