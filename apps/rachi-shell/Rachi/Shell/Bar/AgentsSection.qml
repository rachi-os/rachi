pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// D-007: the section "agents" of the agents island, over the agents source (`sources.agents`: the status of
// `agentctl daemon`, spec 10) and the clock (`sources.clock`). The account in use is named and has a card per
// limit window, two in a row: what the window is (the session, the week, or a limit of a model under the
// name agentctl gives it), the share used, a level, and the time left until it starts again, counted from
// the clock, so it moves once a minute. Every other account is a row: its name, the share of its week and
// when that starts again. The section shows and has no control: nothing is asked of the daemon here. What a
// limit does not say (a share that is not a number, a reset nobody knows or that has passed) is left out.
// Without a daemon or an account one line says so.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var agents: live(has ? sources.agents : null)
    readonly property var clock: live(has ? sources.clock : null)
    readonly property var accounts: agents !== null && Array.isArray(agents.accounts) ? agents.accounts : []
    readonly property bool nothing: accounts.length === 0
    readonly property real now: clock !== null && clock.now instanceof Date ? clock.now.getTime() : NaN
    readonly property int columns: 2
    readonly property var kinds: ({ session: I18n.t("island-agents-session"), weekly: I18n.t("island-agents-weekly") })

    function live(source) {
        return source !== null && source !== undefined && typeof source === "object" && source.available === true ? source : null
    }

    function known(limit) {
        return limit !== null && limit !== undefined && typeof limit === "object" && typeof limit.used === "number"
    }

    function share(limit) {
        return known(limit) ? Math.max(0, Math.min(1, limit.used)) : 0
    }

    function digits(limit) {
        return Number(Math.round(share(limit) * 100)).toLocaleString(Qt.locale(I18n.language), "f", 0)
    }

    function used(limit) {
        return known(limit) ? I18n.t("bar-percent", { percent: digits(limit) }) : ""
    }

    function named(limit) {
        return typeof kinds[limit.kind] === "string" ? kinds[limit.kind] : typeof limit.label === "string" ? limit.label : ""
    }

    // "resets in ...", as the bar says it; nothing when the time is unknown or has passed.
    function resets(limit) {
        const minutes = known(limit) && typeof limit.resetsAtMs === "number" ? Math.floor((limit.resetsAtMs - now) / 60000) : NaN
        if (!(minutes > 0))
            return ""
        const days = Math.floor(minutes / 1440)
        const hours = Math.floor(minutes % 1440 / 60)
        return days > 0 ? I18n.t("bar-agents-reset-days", { days: days, hours: hours })
            : I18n.t("bar-agents-reset-hours", { hours: hours, minutes: minutes % 60 })
    }

    implicitHeight: nothing ? empty.implicitHeight : list.implicitHeight

    component Line: Text {
        elide: Text.ElideRight
        horizontalAlignment: Text.AlignLeft
        color: Theme.color.island.muted
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.bodyS
        font.weight: Math.max(1, Theme.type.weight.regular)
        font.features: { "tnum": 1 }
    }

    component Card: Rectangle {
        id: card

        required property var modelData
        readonly property string value: section.used(modelData)
        readonly property string reset: section.resets(modelData)

        implicitHeight: inside.implicitHeight + Theme.space.l + Theme.space.l
        radius: Theme.component.island.tileRadius
        color: Theme.color.island.raised

        Accessible.role: Accessible.StaticText
        Accessible.name: I18n.t("island-agents-limit-name", { limit: section.named(modelData), percent: section.digits(modelData) })
        Accessible.description: reset

        Column {
            id: inside

            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Theme.space.l
            spacing: Theme.space.xs

            Line {
                objectName: "label"
                width: parent.width
                text: section.named(card.modelData)
            }

            Text {
                objectName: "value"
                width: parent.width
                horizontalAlignment: Text.AlignLeft
                text: card.value
                color: Theme.color.island.primary
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.title
                font.weight: Math.max(1, Theme.type.weight.semibold)
                font.features: { "tnum": 1 }
            }

            Item {
                width: parent.width
                height: Theme.space.l

                Rectangle {
                    objectName: "track"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    height: Theme.space.s
                    radius: height >> 1
                    color: Theme.color.island.line

                    Rectangle {
                        objectName: "fill"
                        anchors.left: parent.left
                        width: Math.round(parent.width * section.share(card.modelData))
                        height: parent.height
                        radius: parent.radius
                        color: Theme.color.island.primary
                    }
                }
            }

            Line {
                objectName: "reset"
                width: parent.width
                visible: text !== ""
                text: card.reset
            }
        }
    }

    Column {
        id: list

        anchors.left: parent.left
        anchors.right: parent.right
        spacing: Theme.component.island.tileGap

        // The account in use: its name, and its limits as cards.
        Repeater {
            model: section.accounts

            Loader {
                id: inUse

                required property var modelData

                anchors.left: parent.left
                anchors.right: parent.right
                active: modelData !== null && modelData.active === true
                visible: active

                sourceComponent: Column {
                    spacing: Theme.component.island.tileGap

                    Line {
                        objectName: "account"
                        width: parent.width
                        color: Theme.color.island.secondary
                        text: typeof inUse.modelData.name === "string" ? inUse.modelData.name : ""
                    }

                    Grid {
                        id: grid

                        width: parent.width
                        columns: section.columns
                        spacing: Theme.component.island.tileGap

                        Repeater {
                            objectName: "cards"
                            model: typeof inUse.modelData.limits === "object" && inUse.modelData.limits !== null ? inUse.modelData.limits : []

                            Card {
                                width: (grid.width - grid.spacing * (section.columns - 1)) / section.columns
                            }
                        }
                    }
                }
            }
        }

        // Every other account: a row with the share of its week.
        Repeater {
            objectName: "others"
            model: section.accounts

            Rectangle {
                id: row

                required property var modelData
                // The weekly window of this account, found by the instantiator below, not by a loop.
                property var week: null

                anchors.left: parent.left
                anchors.right: parent.right
                visible: modelData !== null && modelData.active !== true
                height: Theme.component.island.buttonSize + Theme.space.l
                radius: Theme.component.island.tileRadius
                color: Theme.color.island.raised

                Accessible.role: Accessible.StaticText
                Accessible.name: name.text + ", " + detail.text
                Accessible.description: reset.text

                Instantiator {
                    model: typeof row.modelData.limits === "object" && row.modelData.limits !== null ? row.modelData.limits : []
                    delegate: QtObject {
                        required property var modelData
                        Component.onCompleted: if (modelData.kind === "weekly") row.week = modelData
                    }
                }

                Icon {
                    id: glyph

                    anchors.left: parent.left
                    anchors.leftMargin: Theme.space.l
                    anchors.verticalCenter: parent.verticalCenter
                    name: "bot"
                    size: Icon.M
                    color: Theme.color.island.secondary
                }

                Column {
                    anchors.left: glyph.right
                    anchors.leftMargin: Theme.space.l
                    anchors.right: reset.left
                    anchors.rightMargin: Theme.space.m
                    anchors.verticalCenter: parent.verticalCenter

                    Line {
                        id: name

                        objectName: "name"
                        width: parent.width
                        color: Theme.color.island.primary
                        font.pixelSize: Theme.type.size.body
                        text: typeof row.modelData.name === "string" ? row.modelData.name : ""
                    }

                    Line {
                        id: detail

                        objectName: "detail"
                        width: parent.width
                        visible: text !== ""
                        text: section.known(row.week) ? I18n.t("island-agents-week-used", { percent: section.used(row.week) }) : ""
                    }
                }

                Line {
                    id: reset

                    objectName: "reset"
                    anchors.right: parent.right
                    anchors.rightMargin: Theme.space.l
                    anchors.verticalCenter: parent.verticalCenter
                    text: section.resets(row.week)
                }
            }
        }
    }

    Text {
        id: empty

        objectName: "empty"
        anchors.left: parent.left
        anchors.right: parent.right
        visible: section.nothing
        wrapMode: Text.WordWrap
        horizontalAlignment: Text.AlignLeft
        text: I18n.t("island-agents-empty")
        color: Theme.color.island.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.body
        font.weight: Math.max(1, Theme.type.weight.regular)
    }
}
