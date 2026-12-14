import QtQml
import "../host"
import "../../../qml/experiments" as Experiments
import "../../../qml/experiments/snapshot.js" as Snapshot

// Run by tests/same_result.rs: `rachi-core-qml core_probe.qml <theme file>`. Prints one SNAPSHOT line per
// load result and exits after the third; the test rewrites the file after each line.
QtObject {
    id: root

    property var host: CoreHost {
        onGenerationChanged: root.report()
    }
    property var probe: Experiments.Probe {}
    property int step: 0

    function report() {
        console.log(Snapshot.take(step, host.error === "", probe))
        step++
        if (step === 3)
            Qt.callLater(Qt.quit)
    }

    Component.onCompleted: host.start(Qt.application.arguments[2])
}
