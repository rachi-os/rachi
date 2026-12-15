import QtQuick
import QtTest
import Quickshell

// Run by crates/rachi-vmtest/tests/frame.rs under Quickshell (offscreen): a window with the probe item and a
// click sent to it through Qt's own event path every `RACHI_FRAME_PROBE_GAP_MS`. `RACHI_FRAME_PROBE_DELAY_MS`
// is the fake slow frame. There is no compositor here: the lines say what Qt needs, nothing about a session.
ShellRoot {
    FloatingWindow {
        implicitWidth: 640
        implicitHeight: 360

        FrameProbe {
            id: probe

            anchors.fill: parent
            delayMs: Number(Quickshell.env("RACHI_FRAME_PROBE_DELAY_MS") || 0)
            onMeasured: line => console.log("PROBE " + line)
        }
    }

    TestEvent {
        id: events
    }

    Timer {
        interval: Number(Quickshell.env("RACHI_FRAME_PROBE_GAP_MS") || 300)
        repeat: true
        running: true
        onTriggered: events.mouseClick(probe, 10, 10, Qt.LeftButton, Qt.NoModifier, -1)
    }
}
