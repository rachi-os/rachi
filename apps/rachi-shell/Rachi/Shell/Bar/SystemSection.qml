pragma ComponentBehavior: Bound
import QtQuick
import Rachi.Ui

// D-007: the section "system" of the end island, over the readings of the machine (`sources.system`, 05.12):
// four cards, two in a row, each a label and a value: the load of the processors, the memory in use of the
// total, the temperature, and the rate of the network (received and sent together), in the unit of its size.
// A reading that is not known is a dash, and so is every one before the first line has come: the cards stand
// from the start, so the island keeps its size. While the section is there it is counted in `watchers` of
// the source, which runs its command only then. The section shows and has no control. Without a source one
// line says so.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var system: has && sources.system !== null && sources.system !== undefined
        && typeof sources.system === "object" && sources.system.available === true ? sources.system : null
    readonly property bool nothing: system === null
    readonly property int columns: 2
    readonly property real kilo: 1024
    readonly property string none: I18n.t("island-system-none")
    readonly property var readings: [
        { label: I18n.t("island-system-load"), value: load() },
        { label: I18n.t("island-system-memory"), value: memory() },
        { label: I18n.t("island-system-temperature"), value: temperature() },
        { label: I18n.t("island-system-network"), value: network() }
    ]
    property var watched: null

    // A reading of the source by its name, or NaN: without a source, or when it is not a number.
    function reading(name) {
        const source = section.system
        return source !== null && typeof source[name] === "number" ? source[name] : NaN
    }

    function known(value) {
        return Number.isFinite(value)
    }

    function digits(value, decimals) {
        // Adding nothing turns the zero below zero, which rounding leaves, into a plain one.
        const rounded = decimals > 0 ? value : Math.round(value) + 0
        return Number(rounded).toLocaleString(Qt.locale(I18n.language), "f", decimals)
    }

    function load() {
        const share = reading("load")
        return known(share) ? I18n.t("bar-percent", { percent: digits(share, 0) }) : none
    }

    function memory() {
        const unit = kilo * kilo * kilo
        const used = reading("memoryUsed") / unit
        const total = reading("memoryTotal") / unit
        return known(used) && known(total) ? I18n.t("island-system-memory-value", { used: digits(used, 1), total: digits(total, 0) }) : none
    }

    function temperature() {
        const degrees = reading("temperature")
        return known(degrees) ? I18n.t("island-system-degrees", { degrees: digits(degrees, 0) }) : none
    }

    function network() {
        const rate = reading("down") + reading("up")
        if (!known(rate))
            return none
        if (rate < kilo)
            return I18n.t("island-system-rate-bytes", { rate: digits(rate, 0) })
        if (rate < kilo * kilo)
            return I18n.t("island-system-rate-kilobytes", { rate: digits(rate / kilo, 0) })
        return I18n.t("island-system-rate-megabytes", { rate: digits(rate / kilo / kilo, 1) })
    }

    // Counted in the source that is read now, and out of the one before.
    function watch(source) {
        if (watched === source)
            return
        if (watched !== null)
            watched.watchers -= 1
        watched = source
        if (watched !== null)
            watched.watchers += 1
    }

    onSystemChanged: watch(system)
    Component.onCompleted: watch(system)
    Component.onDestruction: watch(null)

    implicitHeight: nothing ? empty.implicitHeight : grid.implicitHeight

    component Card: Rectangle {
        id: card

        required property var modelData

        implicitHeight: inside.implicitHeight + Theme.space.l + Theme.space.l
        height: implicitHeight
        radius: Theme.component.island.tileRadius
        color: Theme.color.island.raised

        Accessible.role: Accessible.StaticText
        Accessible.name: I18n.t("island-system-card-name", { label: modelData.label, value: modelData.value })

        Column {
            id: inside

            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Theme.space.l
            spacing: Theme.space.xs

            Text {
                objectName: "label"
                width: parent.width
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignLeft
                text: card.modelData.label
                color: Theme.color.island.muted
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.bodyS
                font.weight: Math.max(1, Theme.type.weight.regular)
            }

            Text {
                objectName: "value"
                width: parent.width
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignLeft
                text: card.modelData.value
                color: Theme.color.island.primary
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.title
                font.weight: Math.max(1, Theme.type.weight.semibold)
                font.features: { "tnum": 1 }
            }
        }
    }

    Grid {
        id: grid

        objectName: "grid"
        anchors.left: parent.left
        anchors.right: parent.right
        visible: !section.nothing
        columns: section.columns
        spacing: Theme.component.island.tileGap

        Repeater {
            objectName: "cards"
            model: section.readings

            Card {
                width: (grid.width - grid.spacing * (section.columns - 1)) / section.columns
            }
        }
    }

    Text {
        id: empty

        objectName: "empty"
        anchors.left: parent.left
        anchors.right: parent.right
        visible: section.nothing
        horizontalAlignment: Text.AlignLeft
        wrapMode: Text.WordWrap
        text: I18n.t("island-system-empty")
        color: Theme.color.island.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.body
        font.weight: Math.max(1, Theme.type.weight.regular)
    }
}
