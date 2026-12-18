import QtQml
import QtQuick
import Quickshell.Io

// The host adapter of the shell to the plugins (05.3). It runs `command` (`rachi plugin loads --json`) at start and
// whenever a path it was told to watch changes, and at no other time: a revision.json, or while one does not exist
// the first missing path on the way to it, so nothing is asked from time to time (M9 T83). The Rust side decides
// what is loaded and makes the generation directory g<N>. This file only loads the QML files that answer names (a
// new generation means new URLs, so an updated plugin is compiled again without a restart) and, after
// `releaseDelayMs`, lets the previous generation go.
QtObject {
    id: host

    property var command: []
    property int generation: 0
    property var entries: []
    property var watched: []
    property int releaseDelayMs: 500
    property bool pending: false
    property int stale: 0
    property bool again: false
    property string error: ""
    // How many times the command was run, for the journal and the tests.
    property int asked: 0

    signal generationLoaded(int generation)
    signal generationReleased(int generation)

    function refresh() {
        if (runner.running) {
            host.again = true
            return
        }
        host.asked += 1
        runner.exec(host.stale > 0 ? host.command.concat(["--release", String(host.stale)]) : host.command)
    }

    // The watchers are made again only when the list moved. The command looked before they stood, so
    // what changed in between was seen by nobody: the host asks once more, and stops when the list holds.
    function follow(paths) {
        if (JSON.stringify(paths) === JSON.stringify(host.watched))
            return
        host.watched = paths
        host.again = true
    }

    function apply(text) {
        const report = JSON.parse(text)
        host.follow(report.watch)
        host.pending = report.pending
        if (report.released.indexOf(host.stale) >= 0) {
            host.generationReleased(host.stale)
            host.stale = 0
        }
        if (report.generation === host.generation)
            return
        host.stale = host.generation
        host.generation = report.generation
        host.entries = report.entries
        host.generationLoaded(report.generation)
        if (host.stale > 0)
            releaseTimer.start()
    }

    function finished(text) {
        try {
            host.apply(text)
            host.error = ""
        } catch (cause) {
            host.error = String(cause)
        }
        if (host.again) {
            host.again = false
            host.refresh()
        }
    }

    property Timer releaseTimer: Timer {
        interval: host.releaseDelayMs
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

    property Instantiator loaders: Instantiator {
        model: host.entries
        delegate: Loader {
            required property var modelData
            source: "file://" + modelData.file
        }
    }

    Component.onCompleted: host.refresh()
}
