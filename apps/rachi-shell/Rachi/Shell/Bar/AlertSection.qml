import QtQuick
import Rachi.Ui

// T63, through the centre: the section "alert" of the central island, the one notification `NotifyStage`
// shows (`sources.stage`) as a card with its actions. An action is asked of the daemon and closes the
// centre; the close button dismisses it. The pointer over the card stops its time.
//
// The journal gets one line once a card is shown and the island has had the time to open (`where()`): where
// the card and its first action are on the island's surface, which covers its output (`IslandSurface`), so a
// pointer outside the shell finds them; and one line for each answer.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var stage: has && sources.stage ? sources.stage : null
    readonly property var notify: has && sources.notify ? sources.notify : null
    readonly property var shown: stage !== null ? stage.shown : null
    // Whether the line of the card shown waits for the island to open.
    readonly property alias saying: settle.running

    function point(target) {
        const middle = target.mapToItem(null, target.width / 2, target.height / 2)
        return Math.round(middle.x) + "," + Math.round(middle.y)
    }

    function where() {
        if (shown === null)
            return ""
        const first = card.pill(0)
        return "notification " + shown.id + " is a card at " + point(card.emblem)
            + (first !== null ? ", its action " + card.actions[0].key + " at " + point(first) : "")
    }

    implicitHeight: card.implicitHeight
    onShownChanged: settle.restart()
    // The island makes the section once it has a card to show: that card is said too.
    Component.onCompleted: settle.restart()

    Timer {
        id: settle
        interval: Theme.motion.duration.island + 200
        onTriggered: if (section.shown !== null) console.info("island:", section.where())
    }

    NotifyCard {
        id: card
        objectName: "alert"
        anchors.left: parent.left
        anchors.right: parent.right
        item: section.shown
        onActed: key => {
            console.info("island: notification", section.shown.id, "answered with", key)
            section.notify.invoke(section.shown.id, key)
            section.stage.done()
        }
        onClosed: {
            console.info("island: notification", section.shown.id, "is closed")
            section.notify.dismiss(section.shown.id)
            section.stage.done()
        }
        onHoveredChanged: if (section.stage !== null) section.stage.hovered = hovered
    }
}
