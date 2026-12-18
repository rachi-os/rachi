import QtQuick
import Rachi.Ui

// T63, through the centre: the section "alert" of the central island, the one notification `NotifyStage`
// shows (`sources.stage`) as a card with its actions. An action is asked of the daemon and closes the
// centre; the close button dismisses it. The pointer over the card stops its time.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var stage: has && sources.stage ? sources.stage : null
    readonly property var notify: has && sources.notify ? sources.notify : null
    readonly property var shown: stage !== null ? stage.shown : null

    implicitHeight: card.implicitHeight

    NotifyCard {
        id: card
        objectName: "alert"
        anchors.left: parent.left
        anchors.right: parent.right
        item: section.shown
        onActed: key => {
            section.notify.invoke(section.shown.id, key)
            section.stage.done()
        }
        onClosed: {
            section.notify.dismiss(section.shown.id)
            section.stage.done()
        }
        onHoveredChanged: if (section.stage !== null) section.stage.hovered = hovered
    }
}
