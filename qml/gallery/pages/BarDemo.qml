import QtQuick
import Rachi.Ui

// One bar of the gallery with the modules of D-006 as stand-ins: fixed texts and icons, no data behind them.
// `busy` adds what appears only when there is something to show: notifications, media, the microphone in use.
BarPanel {
    id: bar

    property bool busy: false
    property bool agents: true

    component Label: Text {
        property int barPriority: 0
        property real textSize
        color: Theme.color.fg.secondary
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
        property color ink: Theme.color.fg.secondary
        spacing: Theme.space.xs
        Icon { name: entry.icon; size: Icon.S; color: entry.ink; anchors.verticalCenter: parent.verticalCenter }
        Label { text: entry.label; textSize: entry.textSize; color: entry.ink; visible: text !== ""; anchors.verticalCenter: parent.verticalCenter }
    }

    component Workspace: Rectangle {
        id: workspace
        property int number
        property real textSize
        property bool current: false
        width: 24
        height: 24
        radius: Theme.radius.s
        color: current ? Theme.color.state.selected : "transparent"
        Text {
            anchors.centerIn: parent
            text: workspace.number
            color: workspace.current ? Theme.color.accent.fg : Theme.color.fg.secondary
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
                Workspace { textSize: bar.textSize; number: 1 }
                Workspace { textSize: bar.textSize; number: 2; current: true }
                Workspace { textSize: bar.textSize; number: 3 }
                Workspace { textSize: bar.textSize; number: 4 }
                Workspace { textSize: bar.textSize; number: 5 }
            }
        },
        Entry { textSize: bar.textSize; barPriority: 6; icon: "bell"; label: "3"; ink: Theme.color.accent.fg; width: bar.busy ? implicitWidth : 0; visible: bar.busy },
        BarPanel.Group {
            Entry { textSize: bar.textSize; barPriority: 3; icon: "bot"; label: "Claude 13%"; width: bar.agents ? implicitWidth : 0; visible: bar.agents }
            Label { textSize: bar.textSize; barPriority: 1; text: "resets in 3 d 13 h"; color: Theme.color.fg.muted; width: bar.agents ? implicitWidth : 0; visible: bar.agents }
        }
    ]
    centerItems: [
        BarPanel.Group {
            Label { textSize: bar.textSize; barPriority: 9; text: "14:32"; color: Theme.color.fg.primary; font.weight: Theme.type.weight.medium }
            Label { textSize: bar.textSize; barPriority: 4; text: "Wed, 16 Dec"; color: Theme.color.fg.muted }
        }
    ]
    endItems: [
        BarPanel.Group {
            Entry { textSize: bar.textSize; barPriority: 2; icon: "pause"; width: bar.busy ? implicitWidth : 0; visible: bar.busy }
            Label { textSize: bar.textSize; barPriority: 1; text: "Nils Frahm, Says"; color: Theme.color.fg.muted; width: bar.busy ? implicitWidth : 0; visible: bar.busy }
        },
        BarPanel.Group {
            Entry { textSize: bar.textSize; barPriority: 9; icon: "mic"; ink: Theme.color.status.danger.fg; width: bar.busy ? implicitWidth : 0; visible: bar.busy }
            Label { textSize: bar.textSize; barPriority: 5; text: "RU" }
            Entry { textSize: bar.textSize; barPriority: 7; icon: "wifi" }
            Entry { textSize: bar.textSize; barPriority: 7; icon: "volume-2"; label: "45%" }
            Entry { textSize: bar.textSize; barPriority: 8; icon: "battery-medium"; label: "82%" }
        }
    ]
}
