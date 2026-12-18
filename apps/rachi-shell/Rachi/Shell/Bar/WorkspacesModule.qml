import QtQuick
import Rachi.Ui

// The workspaces of one output, from the desktop source (`workspaces` as the `wm.*` topics give them:
// `id`, `name`, `output`, `index`, `active`, in the order of the places). A workspace is drawn as a square
// with its name, or with its place on this output as the compositor counts it (`index`) when nobody named it; the one in use is marked. A click asks the
// source for the focus (`focus(id)`); the module moves nothing itself.
Item {
    id: module

    property var source: null
    property string output
    property real textSize: Theme.type.size.body
    property real cell: Theme.space.xl
    property int barPriority: 0
    // The colours by role; the bar gives its own set.
    property BarInks inks: BarInks {}
    readonly property bool live: source !== null && typeof source === "object" && source.available === true
    readonly property bool valid: live && Array.isArray(source.workspaces)
    // The squares are placed by hand, each after the one before it, so the width does not depend on being
    // shown: a positioner counts only what is visible, and the panel shows a module only when it has a width.
    readonly property Item last: squares.count > 0 ? squares.itemAt(squares.count - 1) as Item : null
    readonly property real extent: last ? Math.max(0, last.x + (last.mine ? last.width : -gap)) : 0
    readonly property real gap: Theme.space.xxs
    // Something else stands in the place of this module for a moment (an event of the one central island).
    property bool covered: false
    readonly property bool shown: valid && extent > 0 && !covered
    readonly property alias squares: squares

    function ask(id) {
        if (module.valid && typeof module.source.focus === "function")
            module.source.focus(id)
    }

    implicitWidth: extent
    implicitHeight: cell
    width: shown ? implicitWidth : 0
    height: implicitHeight
    visible: shown

    Accessible.role: Accessible.PageTabList
    Accessible.name: I18n.t("bar-workspaces-name")

    Repeater {
        id: squares
        model: module.valid ? module.source.workspaces : []

        delegate: Rectangle {
            id: square

            required property var modelData
            required property int index
            // The place on its output as the compositor counts it (`index` of the `wm` contract); a record
            // without one is no workspace the bar can name, and is not drawn.
            readonly property bool placed: typeof modelData.index === "number" && modelData.index >= 1
            readonly property bool mine: placed && (modelData.output === module.output || module.output === "")
            readonly property var before: index > 0 ? squares.itemAt(index - 1) : null
            readonly property real start: before ? before.start + (before.mine ? before.width + module.gap : 0) : 0
            readonly property bool current: modelData.active === true
            readonly property bool named: typeof modelData.name === "string" && modelData.name !== ""
            readonly property string number: placed ? Number(modelData.index).toLocaleString(Qt.locale(I18n.language), "f", 0) : ""
            readonly property string label: named ? modelData.name : number

            visible: mine
            x: start
            width: Math.max(module.cell, Math.ceil(caption.implicitWidth) + Theme.space.s + Theme.space.s)
            height: module.cell
            radius: module.inks.selectedRadius
            color: current ? module.inks.selected : "transparent"

            Accessible.role: Accessible.PageTab
            Accessible.name: I18n.t(current ? "bar-workspace-current-name" : "bar-workspace-name", { number: label })
            Accessible.onPressAction: module.ask(modelData.id)

            Text {
                id: caption
                anchors.centerIn: parent
                text: square.label
                color: square.current ? module.inks.selectedText : module.inks.secondary
                font.family: Theme.type.family.sans
                font.pixelSize: module.textSize
                font.weight: square.current ? Theme.type.weight.semibold : Theme.type.weight.regular
                font.features: { "tnum": 1 }
            }

            MouseArea {
                anchors.fill: parent
                onClicked: module.ask(square.modelData.id)
            }
        }
    }
}
