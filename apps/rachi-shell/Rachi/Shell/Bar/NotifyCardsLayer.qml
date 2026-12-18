pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// T63, placement `cards` (and the bars without islands): the notifications that pop as black cards under
// the bar at the end side, laid over the whole output on a surface of its own that takes input only on the
// cards (`shapes`). The first cards of `sources.toasts` are drawn, oldest at the top, and a last line says
// how many wait. An action is asked of the daemon, the close button dismisses; both take the card off.
// `offset` is the distance from the edge of the bar's side: its thickness and a gap.
Item {
    id: layer

    property var sources: null
    property string edge: "top"
    property real offset: 0

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var toasts: has && sources.toasts ? sources.toasts : null
    readonly property var notify: has && sources.notify ? sources.notify : null
    readonly property var drawn: toasts !== null ? toasts.drawn : []
    readonly property real cardWidth: Math.min(Theme.component.island.openWidthSide - Theme.space.xl, width - Theme.space.l - Theme.space.l)
    readonly property list<Item> shapes: [stack]

    component Holder: Rectangle {
        radius: Theme.component.island.openRadius - Theme.space.xs
        color: Theme.color.island.bg
    }

    Column {
        id: stack

        anchors.right: parent.right
        anchors.rightMargin: Theme.space.s
        y: layer.edge === "bottom" ? layer.height - layer.offset - height : layer.offset
        spacing: Theme.space.s

        Repeater {
            model: layer.drawn

            Holder {
                id: holder
                required property var modelData
                width: layer.cardWidth
                height: card.implicitHeight + Theme.space.xs + Theme.space.xs

                NotifyCard {
                    id: card
                    anchors.fill: parent
                    anchors.margins: Theme.space.xs
                    item: holder.modelData
                    color: hot ? Qt.rgba(Theme.color.island.danger.r, Theme.color.island.danger.g, Theme.color.island.danger.b, 0.12) : "transparent"
                    onActed: key => {
                        layer.notify.invoke(holder.modelData.id, key)
                    }
                    onClosed: {
                        layer.notify.dismiss(holder.modelData.id)
                    }
                }
            }
        }

        Holder {
            objectName: "waiting"
            width: layer.cardWidth
            visible: layer.toasts !== null && layer.toasts.more > 0
            height: waiting.implicitHeight + Theme.space.s + Theme.space.s

            Text {
                id: waiting
                anchors.centerIn: parent
                text: layer.toasts !== null ? I18n.t("island-notify-waiting", { count: layer.toasts.more }) : ""
                color: Theme.color.island.secondary
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.bodyS
            }
        }
    }
}
