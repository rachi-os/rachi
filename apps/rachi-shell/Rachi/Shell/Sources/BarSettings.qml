import QtQml
import Quickshell.Io

// The host adapter of the shell to the settings of the bar (05.10). It runs `command` (`rachi bar show --json`)
// once at start; the Rust side lays the user's layer over the defaults and knows where the daemons serve. This
// file reads no file and holds no path: it keeps the look (`preset`, `density` for `bar.size`, `position`, `islands`) and
// the sockets of the sources. An answer that cannot be used (no `rachi`, a refusal) leaves the defaults of
// 05.10 and no socket, and is said once; `answered` turns true either way, so the bar is never waited for
// longer than the command runs. A change of the settings while the shell runs is not followed yet (M9 T60).
QtObject {
    id: host

    property var command: []
    property string preset: "islands"
    property string density: "m"
    property string position: "top"
    property string islands: "small"
    property var sockets: ({})
    property bool answered: false
    property string error: ""

    signal loaded()
    signal refused(string message)

    function accept(report) {
        host.preset = report.resolved.look.preset
        host.density = report.resolved.look.size
        host.position = report.resolved.look.position
        host.islands = report.resolved.look.islands === "one" ? "one" : "small"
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
