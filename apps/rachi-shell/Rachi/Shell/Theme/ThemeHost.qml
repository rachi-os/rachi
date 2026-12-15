import QtQml
import QtQuick
import Quickshell.Io

// The host adapter of the shell to the theme (05.2, 05.6). It runs `command` (`rachi theme show --json`) at start
// and whenever a file that answer names changes; the Rust side reads `Theme.json` and checks the whole of it. This
// file reads no file: it writes the checked theme into the `Theme` singleton of `Rachi.Ui` in one call
// (`ThemeFill`, generated from the schema). A refused theme writes nothing, so the previous theme stays; with no
// previous theme there is nothing to show, and the shell ends with `refusedExitCode` after saying which key.
QtObject {
    id: host

    property var command: []
    property int generation: 0
    property string error: ""
    property var watched: []
    property bool pending: false
    property int pollMs: 30000
    property bool again: false
    property string shown: ""
    property int refusedExitCode: 78

    signal loaded(int generation)
    signal refused(string message)

    function refresh() {
        if (runner.running) {
            host.again = true
            return
        }
        runner.exec(host.command)
    }

    // An answer equal to the one already shown (the host asks again while `pending`) writes nothing.
    function accept(report) {
        const answer = JSON.stringify(report.theme)
        host.watched = report.watch
        host.pending = report.pending
        host.error = ""
        if (answer === host.shown)
            return
        fill.fill(report.theme)
        host.shown = answer
        host.generation++
        host.loaded(host.generation)
    }

    function refuse(message) {
        host.error = message
        host.refused(message)
        if (host.generation > 0)
            return
        console.error("rachi-shell: no theme to start with: " + message)
        Qt.exit(host.refusedExitCode)
    }

    function finished(text) {
        let report = null
        try {
            report = JSON.parse(text)
        } catch (cause) {
            report = { error: { message: "the theme command gave no answer: " + String(cause) } }
        }
        if (report.error)
            host.refuse(report.error.message)
        else
            host.accept(report)
        if (host.again) {
            host.again = false
            host.refresh()
        }
    }

    property ThemeFill fill: ThemeFill {}

    // A file watch does not see a file appear; while the user's theme is absent the host asks again from time to time.
    property Timer poll: Timer {
        interval: host.pollMs
        repeat: true
        running: host.pending
        onTriggered: host.refresh()
    }

    property Process runner: Process {
        stdout: StdioCollector {
            onStreamFinished: host.finished(text)
        }
    }

    property Instantiator watchers: Instantiator {
        model: host.watched
        delegate: FileView {
            required property string modelData
            path: modelData
            watchChanges: true
            printErrors: false
            onFileChanged: host.refresh()
        }
    }

    Component.onCompleted: host.refresh()
}
