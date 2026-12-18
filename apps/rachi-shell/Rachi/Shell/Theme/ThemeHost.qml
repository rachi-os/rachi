import QtQml
import QtQuick
import Quickshell.Io

// The host adapter of the shell to the theme (05.2, 05.6). It runs `command` (`rachi theme show --json`) at start
// and whenever a path that answer names changes, and at no other time: while the user's theme does not exist the
// answer names the first missing path on the way to it, so nothing is asked from time to time (M9 T83). The Rust
// side reads `Theme.json` and checks the whole of it. This file reads no file: it writes the checked theme into the
// `Theme` singleton of `Rachi.Ui` in one call (`ThemeFill`, generated from the schema). A refused theme writes
// nothing, so the previous theme stays; with no previous theme there is nothing to show, and the shell ends with
// `refusedExitCode` after saying which key.
QtObject {
    id: host

    property var command: []
    property int generation: 0
    property string error: ""
    property var watched: []
    property bool pending: false
    property bool again: false
    property string shown: ""
    // How many times the command was run, for the journal and the tests.
    property int asked: 0
    property int refusedExitCode: 78

    signal loaded(int generation)
    signal refused(string message)

    function refresh() {
        if (runner.running) {
            host.again = true
            return
        }
        host.asked += 1
        runner.exec(host.command)
    }

    // The watchers are made again only when the list moved. The command looked before they stood, so
    // what changed in between was seen by nobody: the host asks once more, and stops when the list holds.
    function follow(paths) {
        if (JSON.stringify(paths) === JSON.stringify(host.watched))
            return
        host.watched = paths
        host.again = true
    }

    // An answer equal to the one already shown (a watched directory changed, the theme did not) writes nothing.
    function accept(report) {
        const answer = JSON.stringify(report.theme)
        host.follow(report.watch)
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
