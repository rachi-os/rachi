pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// T63: the section "notifications" of the notifications island, the history (owner, 2026-12-18): the
// notifications `sources.notify` lists, grouped by program, each a `NotifyCard` with its actions and close;
// the do-not-disturb switch at the top, the count and "clear all" at the bottom. An action is asked of the
// daemon (`invoke`), close dismisses an active one (`dismiss`) and forgets a closed one (`forget`),
// "clear all" dismisses the active ones and clears the history (`clear`). Opening the section counts
// everything as seen. Without notifications one line says so.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var notify: has && sources.notify !== null && sources.notify !== undefined && sources.notify.available === true ? sources.notify : null
    readonly property var items: notify !== null ? notify.items : []
    readonly property var groups: notify !== null ? notify.groups : []
    readonly property bool nothing: items.length === 0

    function answer(item, key) {
        notify.invoke(item.id, key)
    }

    function close(item) {
        if (item.active)
            notify.dismiss(item.id)
        else
            notify.forget(item.id)
    }

    // The list scrolls past about a dozen cards: an island never grows beyond the screen.
    readonly property real tallest: Theme.component.island.openWidthCenter
    implicitHeight: Math.min(rows.implicitHeight, tallest)
    property var watched: null
    Component.onCompleted: {
        if (notify === null)
            return
        watched = notify
        notify.looking += 1
        notify.seen()
    }
    Component.onDestruction: if (watched !== null) watched.looking -= 1
    readonly property int unread: notify !== null ? notify.unread : 0
    onUnreadChanged: if (notify !== null && visible) notify.seen()

    component Line: Text {
        elide: Text.ElideRight
        horizontalAlignment: Text.AlignLeft
        color: Theme.color.island.muted
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.bodyS
        font.weight: Math.max(1, Theme.type.weight.regular)
        font.features: { "tnum": 1 }
    }

    Flickable {
        id: scroller
        anchors.fill: parent
        contentWidth: width
        contentHeight: rows.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        Column {
            id: rows

            width: scroller.width
            spacing: Theme.space.s

            IslandToggle {
                objectName: "dnd"
                anchors.left: parent.left
                visible: section.notify !== null
                icon: "moon"
                checked: section.notify !== null && section.notify.dnd
                label: I18n.t("island-dnd")
                accessibleName: I18n.t("island-dnd-name")
                onToggled: section.notify.set(!checked)
            }

            Line {
                objectName: "empty"
                width: parent.width
                visible: section.nothing
                horizontalAlignment: Text.AlignHCenter
                topPadding: Theme.space.l
                bottomPadding: Theme.space.l
                text: section.notify === null ? I18n.t("island-notify-none") : I18n.t("island-notify-empty")
            }

            Repeater {
                model: section.groups

                Column {
                    id: group
                    required property var modelData
                    width: rows.width
                    spacing: Theme.space.xs

                    Line {
                        width: parent.width
                        leftPadding: Theme.space.s
                        topPadding: Theme.space.s
                        text: group.modelData.app
                    }

                    Repeater {
                        model: group.modelData.items

                        NotifyCard {
                            required property var modelData
                            width: rows.width
                            item: modelData
                            onActed: key => section.answer(modelData, key)
                            onClosed: section.close(modelData)
                        }
                    }
                }
            }

            Item {
                width: parent.width
                height: clear.height
                visible: !section.nothing

                Line {
                    anchors.left: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    leftPadding: Theme.space.s
                    text: I18n.t("island-notify-count", { count: section.items.length })
                }

                Rectangle {
                    id: clear
                    objectName: "clear"
                    anchors.right: parent.right
                    width: words.implicitWidth + Theme.space.l + Theme.space.l
                    height: Theme.component.island.closeSize - Theme.space.xs
                    radius: height >> 1
                    color: clearHover.hovered ? Theme.color.island.hover : Theme.color.island.line
                    activeFocusOnTab: true

                    Accessible.role: Accessible.Button
                    Accessible.name: words.text
                    Accessible.onPressAction: section.notify.clear()
                    Keys.onReturnPressed: section.notify.clear()
                    Keys.onSpacePressed: section.notify.clear()

                    Text {
                        id: words
                        anchors.centerIn: parent
                        text: I18n.t("island-notify-clear")
                        color: Theme.color.island.primary
                        font.family: Theme.type.family.sans
                        font.pixelSize: Theme.type.size.bodyS
                        font.weight: Math.max(1, Theme.type.weight.medium)
                    }

                    HoverHandler { id: clearHover }
                    TapHandler { onTapped: section.notify.clear() }
                }
            }
        }
    }
}
