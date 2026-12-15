import QtQml
import QtQuick
import Quickshell.Io

// The host adapter of the shell to the plugins (05.3). It runs `command` (`rachi plugin loads --json`) at start and
// whenever a revision.json it was told to watch changes; the Rust side decides what is loaded and makes the generation
// directory g<N>. This file only loads the QML files that answer names (a new generation means new URLs, so an updated
// plugin is compiled again without a restart) and, after `releaseDelayMs`, lets the previous generation go.
QtObject {
    id: host

    property var command: []
    property int generation: 0
    property var entries: []
    property var watched: []
    property int releaseDelayMs: 500
    property int pollMs: 5000
    property bool pending: false
    property int stale: 0
    property bool again: false
    property string error: ""

    signal generationLoaded(int generation)
    signal generationReleased(int generation)

    function refresh() {
        if (runner.running) {
            host.again = true
            return
        }
        runner.exec(host.stale > 0 ? host.command.concat(["--release", String(host.stale)]) : host.command)
    }

    function apply(text) {
        const report = JSON.parse(text)
        host.watched = report.watch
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

    // A file watch does not see a file appear; until every revision.json exists the host asks again from time to time.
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

    property Instantiator loaders: Instantiator {
        model: host.entries
        delegate: Loader {
            required property var modelData
            source: "file://" + modelData.file
        }
    }

    Component.onCompleted: host.refresh()
}
