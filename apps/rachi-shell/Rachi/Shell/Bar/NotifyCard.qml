pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// One notification as a card (T63, the mockup of 2026-12-18): a bell in a circle of the program's colour
// (`tone`, which the daemon gives: the same program, the same colour), the summary in bold with the program
// and the time muted beside it, the text, the actions as pills with the first one stressed, and a close
// button. A critical one has a red tint. `item` is an item of `NotifyList`; the card asks nothing itself:
// `acted(key)` and `closed()` say what was pressed. A card that closed already has no actions to offer.
Rectangle {
    id: card

    property var item: null
    readonly property bool has: item !== null && typeof item === "object"
    readonly property bool hot: has && item.urgency === "critical"
    readonly property var actions: has && item.active ? item.actions : []
    readonly property var circles: [Theme.color.status.info.bg, Theme.color.status.success.bg, Theme.color.status.warning.bg,
        Theme.color.accent.bg]
    readonly property color circle: hot ? Theme.color.status.danger.bg : circles[has ? item.tone % circles.length : 0]
    readonly property bool hovered: hover.hovered
    // The bell in its circle: a place on the card that answers nothing when pressed.
    readonly property Item emblem: badge

    signal acted(string key)
    signal closed()

    // The pill of the action at `index`, or null.
    function pill(index) {
        return index < actions.length ? pills.itemAt(index) : null
    }

    function time(at) {
        return at > 0 ? new Date(at).toLocaleTimeString(Qt.locale(I18n.language), Locale.ShortFormat) : ""
    }

    objectName: has ? "card-" + item.id : "card"
    implicitHeight: Math.max(Theme.component.island.closeSize, text.implicitHeight) + Theme.space.l + Theme.space.l
    radius: Theme.component.island.tileRadius
    color: hot ? Qt.rgba(Theme.color.island.danger.r, Theme.color.island.danger.g, Theme.color.island.danger.b, 0.12) : Theme.color.island.raised
    border.width: hot ? Theme.component.barPanel.border.width : 0
    border.color: Qt.rgba(Theme.color.island.danger.r, Theme.color.island.danger.g, Theme.color.island.danger.b, 0.45)

    Accessible.role: Accessible.Notification
    Accessible.name: has ? item.app + ", " + item.summary : ""
    Accessible.description: has ? item.body : ""

    HoverHandler { id: hover }

    component Pill: Rectangle {
        id: pill

        property string label
        property bool main: false
        property string accessibleName: label

        signal pressed()

        implicitWidth: words.implicitWidth + Theme.space.l + Theme.space.l
        implicitHeight: Theme.component.island.closeSize - Theme.space.xs
        radius: height >> 1
        color: main ? Qt.rgba(Theme.color.island.accent.r, Theme.color.island.accent.g, Theme.color.island.accent.b, card.hot ? 0 : 0.2)
            : pillHover.hovered ? Theme.color.island.hover : Theme.color.island.line
        activeFocusOnTab: true

        Accessible.role: Accessible.Button
        Accessible.name: accessibleName
        Accessible.onPressAction: pill.pressed()
        Keys.onReturnPressed: pill.pressed()
        Keys.onSpacePressed: pill.pressed()

        Rectangle {
            anchors.fill: parent
            radius: parent.radius
            visible: pill.main && card.hot
            color: Qt.rgba(Theme.color.island.danger.r, Theme.color.island.danger.g, Theme.color.island.danger.b, 0.25)
        }

        Text {
            id: words
            anchors.centerIn: parent
            text: pill.label
            color: pill.main ? (card.hot ? Theme.color.island.danger : Theme.color.island.accent) : Theme.color.island.primary
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.bodyS
            font.weight: Math.max(1, Theme.type.weight.medium)
        }

        HoverHandler { id: pillHover }
        TapHandler { onTapped: pill.pressed() }
    }

    Rectangle {
        id: badge
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.margins: Theme.space.l
        width: Theme.component.island.closeSize + Theme.space.xs
        height: width
        radius: width >> 1
        color: card.circle

        Icon {
            anchors.centerIn: parent
            name: "bell"
            size: Icon.S
            color: Theme.color.island.primary
        }
    }

    Column {
        id: text
        anchors.left: badge.right
        anchors.right: close.left
        anchors.top: parent.top
        anchors.leftMargin: Theme.space.m
        anchors.topMargin: Theme.space.l
        spacing: Theme.space.xs

        Text {
            width: parent.width
            elide: Text.ElideRight
            horizontalAlignment: Text.AlignLeft
            textFormat: Text.StyledText
            text: card.has ? "<b>" + escaped(card.item.summary !== "" ? card.item.summary : card.item.app) + "</b>"
                + "<font color=\"" + Theme.color.island.muted + "\"> · " + escaped(card.item.app) + " · " + card.time(card.item.at) + "</font>" : ""
            color: Theme.color.island.primary
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.bodyS
            font.features: { "tnum": 1 }

            function escaped(words) {
                return words.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            }
        }

        Text {
            objectName: "body"
            width: parent.width
            visible: text !== ""
            wrapMode: Text.Wrap
            maximumLineCount: 4
            elide: Text.ElideRight
            horizontalAlignment: Text.AlignLeft
            textFormat: Text.PlainText
            text: card.has ? card.item.body : ""
            color: Theme.color.island.secondary
            font.family: Theme.type.family.sans
            font.pixelSize: Theme.type.size.bodyS
        }

        Flow {
            width: parent.width
            visible: card.actions.length > 0
            spacing: Theme.space.xs
            topPadding: Theme.space.xs

            Repeater {
                id: pills
                model: card.actions

                Pill {
                    required property var modelData
                    required property int index
                    objectName: card.has ? "action-" + card.item.id + "-" + modelData.key : ""
                    label: modelData.label
                    main: index === 0
                    onPressed: card.acted(modelData.key)
                }
            }
        }
    }

    Rectangle {
        id: close
        objectName: card.has ? "close-" + card.item.id : "close"
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Theme.space.s
        width: Theme.component.island.closeSize
        height: width
        radius: Theme.space.s
        color: closeHover.hovered ? Theme.color.island.hover : "transparent"
        activeFocusOnTab: true

        Accessible.role: Accessible.Button
        Accessible.name: I18n.t("island-notify-close")
        Accessible.onPressAction: card.closed()
        Keys.onReturnPressed: card.closed()
        Keys.onSpacePressed: card.closed()

        Icon {
            anchors.centerIn: parent
            name: "x"
            size: Icon.S
            color: Theme.color.island.secondary
        }

        HoverHandler { id: closeHover }
        TapHandler { onTapped: card.closed() }
    }
}
