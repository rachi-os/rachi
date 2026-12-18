pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// T63, placement `island`: the section "toasts" of the notifications island, which the shell opens itself
// (no round button) while `sources.toasts` has a stack: its last cards, newest at the bottom, and how many
// more there are. An action is asked of the daemon, the close button dismisses; both take the card off.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var toasts: has && sources.toasts ? sources.toasts : null
    readonly property var notify: has && sources.notify ? sources.notify : null
    readonly property var drawn: toasts !== null ? toasts.drawn : []

    implicitHeight: rows.implicitHeight

    Column {
        id: rows

        anchors.left: parent.left
        anchors.right: parent.right
        spacing: Theme.space.xs

        Repeater {
            model: section.drawn

            NotifyCard {
                required property var modelData
                width: rows.width
                item: modelData
                onActed: key => {
                    section.notify.invoke(modelData.id, key)
                }
                onClosed: {
                    section.notify.dismiss(modelData.id)
                }
            }
        }

        Text {
            objectName: "more"
            width: parent.width
            visible: section.toasts !== null && section.toasts.more > 0
            horizontalAlignment: Text.AlignHCenter
            text: section.toasts !== null ? I18n.t("island-notify-more", { count: section.toasts.more }) : ""
            color: Theme.color.island.muted
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.bodyS
        }
    }
}
