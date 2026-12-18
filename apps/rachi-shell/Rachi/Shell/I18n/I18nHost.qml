import QtQml
import QtQuick
import Quickshell.Io
import Rachi.Ui

// The host adapter of the shell to the translations (05.2, 23.2). It runs `command` (`rachi i18n show --json`) at
// start and whenever a path that answer names changes, and at no other time: while the user's language file does not
// exist the answer names the first missing path on the way to it, so nothing is asked from time to time (M9 T83).
// The Rust side chooses the language, reads the catalogs and walks the fallback chain. This file reads no file and
// has no rule of a language: it puts the answer into the `I18n` singleton of `Rachi.Ui`, and what is bound to
// `I18n.t` is drawn again. An answer that cannot be read writes nothing, so the previous catalog stays; with no
// catalog at all every text is shown as its id, and the shell runs on.
QtObject {
    id: host

    property var command: []
    property int generation: 0
    property string error: ""
    property var problems: []
    property var watched: []
    property bool pending: false
    property bool again: false
    property string shown: ""
    // How many times the command was run, for the journal and the tests.
    property int asked: 0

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

    // An answer equal to the one already shown (a watched directory changed, the language did not) writes nothing.
    function accept(report) {
        const answer = JSON.stringify([report.lang, report.messages, report.plurals])
        host.follow(report.watch)
        host.pending = report.pending
        host.problems = report.problems
        host.error = ""
        if (answer === host.shown)
            return
        I18n.plurals = report.plurals
        I18n.catalog = report.messages
        I18n.language = report.lang
        host.shown = answer
        host.generation++
        host.loaded(host.generation)
    }

    function refuse(message) {
        host.error = message
        console.error("rachi-shell: the translations stay as they are: " + message)
        host.refused(message)
    }

    function finished(text) {
        let report = null
        try {
            report = JSON.parse(text)
        } catch (cause) {
            report = { error: { message: "the i18n command gave no answer: " + String(cause) } }
        }
        if (report.error || !report.messages)
            host.refuse(report.error ? report.error.message : "the i18n command gave no catalog")
        else
            host.accept(report)
        if (host.again) {
            host.again = false
            host.refresh()
        }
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
