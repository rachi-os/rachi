pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// D-007: the section "timer" of the central island, over the countdown of the shell (`sources.timer`). At
// rest: the three modes (timer, pomodoro, stopwatch), the start button, and for the timer a ruler of 30
// minutes with the time beside it: a press or a drag on the ruler sets the minutes. While it runs, and after
// the time is up: the stop button and the time. A press changes the countdown and nothing else of the island.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var timer: has && sources.timer !== null && sources.timer !== undefined
        && typeof sources.timer === "object" && sources.timer.available === true ? sources.timer : null
    readonly property bool busy: timer !== null && timer.busy === true
    readonly property color ink: Theme.color.island.accent
    readonly property var names: ({
        timer: I18n.t("island-timer-mode-timer"),
        pomodoro: I18n.t("island-timer-mode-pomodoro"),
        stopwatch: I18n.t("island-timer-mode-stopwatch")
    })
    readonly property int marks: 31
    readonly property int labelEvery: 5

    implicitHeight: busy ? going.height : setting.implicitHeight
    visible: timer !== null

    // A pill with a text or an icon: start and stop.
    component Pill: Rectangle {
        id: pill

        property string text
        property string icon
        property string accessibleName

        signal pressed()

        implicitWidth: Math.max(height, content.implicitWidth + Theme.space.xl + Theme.space.xl)
        implicitHeight: Theme.space.xl + Theme.space.xl
        width: implicitWidth
        height: implicitHeight
        radius: height >> 1
        color: hover.hovered ? Theme.color.island.hover : Theme.color.island.raised
        border.width: activeFocus ? Theme.component.barPanel.border.width + Theme.component.barPanel.border.width : 0
        border.color: Theme.color.island.focus
        activeFocusOnTab: true

        Accessible.role: Accessible.Button
        Accessible.name: accessibleName
        Accessible.onPressAction: pressed()
        Keys.onReturnPressed: pressed()
        Keys.onSpacePressed: pressed()

        Row {
            id: content

            anchors.centerIn: parent

            Loader {
                active: pill.icon !== ""
                visible: active
                sourceComponent: Icon { name: pill.icon; size: Icon.M; color: section.ink }
            }

            Text {
                visible: text !== ""
                text: pill.text
                color: section.ink
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.bodyS
                font.weight: Math.max(1, Theme.type.weight.semibold)
            }
        }

        HoverHandler { id: hover }

        MouseArea {
            anchors.fill: parent
            onClicked: pill.pressed()
        }
    }

    Column {
        id: setting

        anchors.left: parent.left
        anchors.right: parent.right
        spacing: Theme.space.s
        visible: !section.busy

        Item {
            anchors.left: parent.left
            anchors.right: parent.right
            height: start.height

            Row {
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                spacing: Theme.space.xl

                Repeater {
                    model: section.timer !== null ? section.timer.modes : []

                    Text {
                        id: choice

                        required property string modelData
                        readonly property bool chosen: section.timer !== null && section.timer.mode === modelData
                        property string accessibleName: text

                        function choose() {
                            section.timer.choose(modelData)
                        }

                        objectName: "mode-" + modelData
                        text: section.names[modelData]
                        color: chosen ? Theme.color.island.primary : Theme.color.island.secondary
                        font.family: Theme.type.family.sans
                        font.pixelSize: Theme.type.size.bodyS
                        font.weight: Math.max(1, Theme.type.weight.medium)
                        bottomPadding: Theme.space.xs
                        activeFocusOnTab: true

                        Accessible.role: Accessible.RadioButton
                        Accessible.name: accessibleName
                        Accessible.checkable: true
                        Accessible.checked: chosen
                        Accessible.onPressAction: choose()
                        Keys.onReturnPressed: choose()
                        Keys.onSpacePressed: choose()

                        Rectangle {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            height: Theme.space.xxs
                            color: choice.activeFocus ? Theme.color.island.focus : section.ink
                            visible: choice.chosen || choice.activeFocus
                        }

                        MouseArea {
                            anchors.fill: parent
                            onClicked: choice.choose()
                        }
                    }
                }
            }

            Pill {
                id: start

                objectName: "start"
                anchors.right: parent.right
                text: I18n.t("island-timer-start")
                accessibleName: text
                onPressed: section.timer.start()
            }
        }

        Item {
            anchors.left: parent.left
            anchors.right: parent.right
            height: Theme.component.island.tileHeight - Theme.space.l

            Item {
                id: ruler

                readonly property bool shown: section.timer !== null && section.timer.mode === "timer"
                readonly property int minutes: section.timer !== null ? section.timer.minutes : 0
                readonly property bool mirrored: LayoutMirroring.enabled
                property string accessibleName: I18n.t("island-timer-minutes-name")

                function set(across) {
                    const part = Math.max(0, Math.min(1, across / width))
                    section.timer.setMinutes((mirrored ? 1 - part : part) * (section.marks - 1))
                }

                objectName: "ruler"
                anchors.left: parent.left
                anchors.right: clock.left
                anchors.rightMargin: Theme.space.xl
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                visible: shown
                activeFocusOnTab: true

                Accessible.role: Accessible.Slider
                Accessible.name: accessibleName
                Keys.onLeftPressed: section.timer.setMinutes(minutes + (mirrored ? 1 : -1))
                Keys.onRightPressed: section.timer.setMinutes(minutes + (mirrored ? -1 : 1))

                Repeater {
                    model: section.marks

                    Item {
                        id: mark

                        required property int index
                        readonly property bool named: index % section.labelEvery === 0

                        anchors.left: parent.left
                        anchors.leftMargin: (ruler.width - width) * index / (section.marks - 1)
                        width: Theme.space.xxs + 1
                        height: ruler.height

                        Loader {
                            active: mark.named
                            anchors.horizontalCenter: parent.horizontalCenter
                            sourceComponent: Text {
                                text: Math.max(1, mark.index)
                                color: section.ink
                                font.family: Theme.type.family.sans
                                font.pixelSize: Theme.type.size.bodyS
                                font.features: ({ "tnum": 1 })
                            }
                        }

                        Rectangle {
                            anchors.bottom: parent.bottom
                            width: parent.width
                            height: parent.height >> 1
                            radius: width >> 1
                            color: mark.index <= ruler.minutes ? section.ink : Theme.color.island.line
                        }
                    }
                }

                Rectangle {
                    anchors.fill: parent
                    anchors.margins: -Theme.space.xs
                    radius: Theme.space.xs
                    color: "transparent"
                    border.width: Theme.component.barPanel.border.width + Theme.component.barPanel.border.width
                    border.color: Theme.color.island.focus
                    visible: ruler.activeFocus
                }

                MouseArea {
                    anchors.fill: parent
                    onPressed: mouse => ruler.set(mouse.x)
                    onPositionChanged: mouse => ruler.set(mouse.x)
                }
            }

            Text {
                id: clock

                objectName: "clock"
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                text: section.timer !== null ? section.timer.text : ""
                color: section.ink
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.display
                font.features: ({ "tnum": 1 })
            }
        }
    }

    Item {
        id: going

        anchors.left: parent.left
        anchors.right: parent.right
        height: Theme.component.island.tileHeight - Theme.space.m
        visible: section.busy

        Pill {
            objectName: "stop"
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            icon: "x"
            accessibleName: I18n.t("island-timer-stop")
            onPressed: section.timer.stop()
        }

        Text {
            objectName: "label"
            anchors.right: time.left
            anchors.rightMargin: Theme.space.xl
            anchors.verticalCenter: parent.verticalCenter
            text: section.timer === null ? "" : section.timer.ended ? I18n.t("island-timer-ended") : section.names[section.timer.mode]
            color: section.ink
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.bodyS
            font.weight: Math.max(1, Theme.type.weight.medium)
        }

        Text {
            id: time

            objectName: "running"
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            text: section.timer !== null ? section.timer.text : ""
            color: section.ink
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.display
            font.features: ({ "tnum": 1 })
        }
    }
}
