import QtQuick

// TEST ONLY, never packaged (the package takes `shell.qml` and `Rachi/`). The item of `ui_frame_budget`: an
// input event changes its colour, and it reports when the frame with the change left the window and when the
// frame after it did. One line per input goes out through `measured`; the arithmetic and the budget are in
// crates/rachi-vmtest/tests/frame.rs, and what the times do and do not cover is in the README beside this file.
//
// stamp   the time the event itself carries (milliseconds of the compositor's clock; made up by Qt Test)
// handled the wall clock when the handler ran
// swapped the wall clock when the window swapped the frame that shows the change
// next    the wall clock when the window swapped the frame after it: on Wayland a window draws again only
//         after the compositor took the previous frame into a frame of the output
// quiet   how long no frame had left the window before the input. The swap after the change is taken for the
//         frame that shows it, which holds for a window at rest only (a frame already on its way would be
//         counted instead), so the reader drops an input that came into a window that was drawing
Rectangle {
    id: probe

    // The fake slow frame: the change reaches the scene this long after the input.
    property int delayMs: 0
    property int sample: 0
    property int stage: 0
    property double stamp: 0
    property double handled: 0
    property double swapped: 0
    property double quiet: 0
    property double lastSwap: 0
    property bool lit: false

    signal measured(string line)

    function input(stamp) {
        if (probe.stage !== 0) {
            probe.measured("overrun sample=" + probe.sample)
            return
        }
        probe.stamp = stamp
        probe.handled = Date.now()
        probe.quiet = probe.handled - probe.lastSwap
        probe.stage = 1
        if (probe.delayMs > 0)
            slow.start()
        else
            probe.lit = !probe.lit
    }

    function frame() {
        const now = Date.now()
        if (probe.stage === 2) {
            probe.stage = 3
            probe.swapped = now
            follower.visible = !follower.visible
        } else if (probe.stage === 3) {
            probe.stage = 0
            probe.sample += 1
            probe.measured("frame sample=" + probe.sample + " stamp=" + probe.stamp + " handled=" + probe.handled
                + " swapped=" + probe.swapped + " next=" + now + " quiet=" + probe.quiet)
        }
        probe.lastSwap = now
    }

    color: probe.lit ? "#ffffff" : "#000000"
    onLitChanged: probe.stage = 2

    Timer {
        id: slow

        interval: probe.delayMs
        onTriggered: probe.lit = !probe.lit
    }

    // Changed when the first frame is out, so that a second frame is drawn.
    Rectangle {
        id: follower

        width: 8
        height: 8
        color: "#808080"
    }

    Connections {
        function onFrameSwapped() {
            probe.frame()
        }

        target: probe.Window.window
    }

    TapHandler {
        onTapped: (eventPoint, button) => probe.input(eventPoint.timestamp)
    }
}
