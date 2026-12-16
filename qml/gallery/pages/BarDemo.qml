import QtQuick
import Rachi.Ui

// One bar of the gallery with the modules of D-006 as stand-ins: fixed texts and icons, no data behind them.
// `busy` adds what appears only when there is something to show: notifications, media, the microphone in use.
BarPanel {
    id: bar

    property bool busy: false
    property bool agents: true
    // D-007: on the black islands the texts take the roles of the island, the same in both schemes.
    readonly property bool island: kind === BarPanel.Islands
    readonly property color primary: island ? Theme.color.island.primary : Theme.color.fg.primary
    readonly property color secondary: island ? Theme.color.island.secondary : Theme.color.fg.secondary
    readonly property color muted: island ? Theme.color.island.muted : Theme.color.fg.muted
    readonly property color accent: island ? Theme.color.island.accent : Theme.color.accent.fg
    readonly property color danger: island ? Theme.color.island.danger : Theme.color.status.danger.fg

    component Label: Text {
        property int barPriority: 0
        property real textSize
        property var look: null
        color: look ? look.secondary : Theme.color.fg.secondary
        font.family: Theme.type.family.sans
        font.pixelSize: textSize
        font.features: { "tnum": 1 }
    }

    component Entry: Row {
        id: entry
        property int barPriority: 0
        property string icon
        property real textSize
        property string label
        property var look: null
        property color ink: look ? look.secondary : Theme.color.fg.secondary
        spacing: Theme.space.xs
        Icon { name: entry.icon; size: Icon.S; color: entry.ink; anchors.verticalCenter: parent.verticalCenter }
        Label { look: entry.look; text: entry.label; textSize: entry.textSize; color: entry.ink; visible: text !== ""; anchors.verticalCenter: parent.verticalCenter }
    }

    component Workspace: Rectangle {
        id: workspace
        property int number
        property real textSize
        property bool current: false
        property var look: null
        readonly property bool island: look !== null && look.island
        width: 24
        height: 24
        radius: island ? Theme.radius.full : Theme.radius.s
        color: !current ? "transparent" : island ? Theme.color.island.selected : Theme.color.state.selected
        Text {
            anchors.centerIn: parent
            text: workspace.number
            color: !workspace.current ? (workspace.look ? workspace.look.secondary : Theme.color.fg.secondary) : workspace.island ? Theme.color.island.selectedText : Theme.color.accent.fg
            font.family: Theme.type.family.sans
            font.pixelSize: workspace.textSize
            font.weight: workspace.current ? Theme.type.weight.semibold : Theme.type.weight.regular
        }
    }

    accessibleName: I18n.t("gallery-bar-name")

    startItems: [
        BarPanel.Group {
            tight: true
            Row {
                property int barPriority: 9
                spacing: Theme.space.xxs
                Workspace { look: bar; textSize: bar.textSize; number: 1 }
                Workspace { look: bar; textSize: bar.textSize; number: 2; current: true }
                Workspace { look: bar; textSize: bar.textSize; number: 3 }
                Workspace { look: bar; textSize: bar.textSize; number: 4 }
                Workspace { look: bar; textSize: bar.textSize; number: 5 }
            }
        },
        Entry { look: bar; textSize: bar.textSize; barPriority: 6; icon: "bell"; label: "3"; ink: bar.accent; width: bar.busy ? implicitWidth : 0; visible: bar.busy },
        BarPanel.Group {
            Entry { look: bar; textSize: bar.textSize; barPriority: 3; icon: "bot"; label: "Claude 13%"; width: bar.agents ? implicitWidth : 0; visible: bar.agents }
            Label { look: bar; textSize: bar.textSize; barPriority: 1; text: "resets in 3 d 13 h"; color: bar.muted; width: bar.agents ? implicitWidth : 0; visible: bar.agents }
        }
    ]
    centerItems: [
        BarPanel.Group {
            Label { look: bar; textSize: bar.textSize; barPriority: 9; text: "14:32"; color: bar.primary; font.weight: Theme.type.weight.medium }
            Label { look: bar; textSize: bar.textSize; barPriority: 4; text: "Wed, 16 Dec"; color: bar.muted }
        }
    ]
    endItems: [
        BarPanel.Group {
            Entry { look: bar; textSize: bar.textSize; barPriority: 2; icon: "pause"; width: bar.busy ? implicitWidth : 0; visible: bar.busy }
            Label { look: bar; textSize: bar.textSize; barPriority: 1; text: "Nils Frahm, Says"; color: bar.muted; width: bar.busy ? implicitWidth : 0; visible: bar.busy }
        },
        BarPanel.Group {
            Entry { look: bar; textSize: bar.textSize; barPriority: 9; icon: "mic"; ink: bar.danger; width: bar.busy ? implicitWidth : 0; visible: bar.busy }
            Label { look: bar; textSize: bar.textSize; barPriority: 5; text: "RU" }
            Entry { look: bar; textSize: bar.textSize; barPriority: 7; icon: "wifi" }
            Entry { look: bar; textSize: bar.textSize; barPriority: 7; icon: "volume-2"; label: "45%" }
            Entry { look: bar; textSize: bar.textSize; barPriority: 8; icon: "battery-medium"; label: "82%" }
        }
    ]
}
