import QtQml
import Rachi.Core
import Rachi.Ui

// The Rachi.Core host: Rust checks and watches Theme.json; this file only writes the typed singletons.
// Same job as qml/experiments/FixtureHost.qml, so the same Probe sees the same result.
QtObject {
    id: host

    property string error: ""
    property int generation: 0

    function start(path) {
        I18n.catalog = JSON.parse(source.catalog("en"))
        source.start(path)
    }

    function fill(flat) {
        for (const path of Object.keys(flat)) {
            const parts = path.split(".")
            let target = Theme
            for (const part of parts.slice(0, -1))
                target = target[part]
            target[parts[parts.length - 1]] = flat[path]
        }
    }

    property ThemeSource source: ThemeSource {
        onLoaded: flat => {
            host.fill(JSON.parse(flat))
            host.error = ""
            host.generation++
        }
        onFailed: message => {
            host.error = message
            host.generation++
        }
    }
}
