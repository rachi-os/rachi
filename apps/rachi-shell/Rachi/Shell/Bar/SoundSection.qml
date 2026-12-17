import QtQuick
import Rachi.Ui

// D-007: the section "sound of programs" of the end island: one level per program that plays sound now
// (`sources.programs`: the playback streams of PipeWire, ADR-0065: no service of ours in between), named as
// the program names itself. A drag asks the stream for that volume; the row follows the stream. The general
// volume is in "controls" and not here. Without PipeWire or without a playing program one line says so.
Item {
    id: section

    property var sources: null

    readonly property bool has: sources !== null && typeof sources === "object"
    readonly property var programs: has && sources.programs !== null && sources.programs !== undefined
        && typeof sources.programs === "object" && sources.programs.available === true ? sources.programs : null
    readonly property var streams: programs !== null && Array.isArray(programs.streams) ? programs.streams : []
    readonly property bool nothing: streams.length === 0
    readonly property real full: 100
    readonly property real step: 0.05

    function whole(percent) {
        return Number(Math.round(percent)).toLocaleString(Qt.locale(I18n.language), "f", 0)
    }

    implicitHeight: nothing ? empty.implicitHeight : list.implicitHeight

    Column {
        id: list

        anchors.left: parent.left
        anchors.right: parent.right

        Repeater {
            id: rows

            objectName: "rows"
            model: section.streams

            IslandLevel {
                required property var modelData
                readonly property bool known: modelData !== null && Number.isFinite(modelData.percent)

                anchors.left: parent.left
                anchors.right: parent.right
                label: modelData.name
                value: known ? modelData.percent / section.full : 0
                step: section.step
                valueText: I18n.t("bar-percent", { percent: section.whole(known ? modelData.percent : 0) })
                accessibleName: I18n.t("island-sound-program-name", { program: modelData.name })
                onMoved: value => modelData.set(value * section.full)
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
        text: I18n.t("island-sound-empty")
        color: Theme.color.island.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: Theme.type.size.body
        font.weight: Math.max(1, Theme.type.weight.regular)
    }
}
