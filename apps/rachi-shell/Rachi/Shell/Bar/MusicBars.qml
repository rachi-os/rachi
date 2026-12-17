pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// D-007: the bars beside what plays: seven thin bars that move while music plays. They move only while
// `playing`, the motion of the theme is on and the bars are on screen; otherwise they stand at one height and
// nothing is animated, so a bar at rest asks for no frame.
Row {
    id: bars

    property bool playing: false
    property color ink: Theme.color.island.accent
    readonly property int count: 7
    readonly property bool moving: playing && visible && Theme.ui.motion === "normal" && Theme.ui.effects !== "none"
    readonly property real low: Theme.space.xs
    readonly property real high: Theme.space.l + Theme.space.xxs
    readonly property real still: Theme.space.s
    readonly property int beat: Theme.motion.duration.island + Theme.motion.duration.island
    // Each bar starts at another point of the beat, as parts of it.
    readonly property var starts: [0, 3, 6, 1, 4, 7, 2]
    readonly property int parts: 8

    height: high
    spacing: Theme.space.xxs

    Repeater {
        model: bars.count

        Item {
            id: slot

            required property int index
            readonly property real from: bars.low + (bars.high - bars.low) * bars.starts[index] / bars.parts

            width: Theme.space.xxs
            height: bars.high

            Rectangle {
                id: bar

                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                height: bars.still
                radius: width >> 1
                color: bars.ink

                SequentialAnimation on height {
                    running: bars.moving
                    loops: Animation.Infinite
                    alwaysRunToEnd: false
                    onStopped: bar.height = bars.still

                    NumberAnimation { from: slot.from; to: bars.high; duration: bars.beat * (bars.high - slot.from) / (bars.high - bars.low); easing.type: Easing.InOutSine }
                    NumberAnimation { from: bars.high; to: bars.low; duration: bars.beat; easing.type: Easing.InOutSine }
                    NumberAnimation { from: bars.low; to: slot.from; duration: bars.beat * (slot.from - bars.low) / (bars.high - bars.low); easing.type: Easing.InOutSine }
                }
            }
        }
    }
}
