import QtQml
import Rachi.Core

QtObject {
    id: root

    property Probe probe: Probe {
        onBumped: value => {
            console.log("bumped " + value)
            Qt.exit(value === 42 ? 0 : 1)
        }
    }

    Component.onCompleted: {
        probe.value = 40
        console.log("value " + probe.value)
        probe.bump(2)
    }
}
