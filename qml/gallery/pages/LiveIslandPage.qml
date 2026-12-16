import QtQuick
import Rachi.Ui

// Gallery page of `LiveIsland` (D-007): a bar of black islands over the wallpaper stand-in and one island of it
// open in its place. `open` names it: "center" (the centre with one of its sections), "end" (the end group
// with one of its own, from the end side), "" (closed). The sections are placeholders: the real ones are not
// built, and neither are the round buttons that lead from one section of an island to the next.
Item {
    id: page

    property string open: "center"
    property string backdrop: "dusk"
    readonly property alias opened: island.opened

    implicitWidth: 1280
    implicitHeight: 500

    function apply() {
        island.shut()
        if (page.open === "")
            return
        const lane = page.open === "center" ? BarPanel.Center : BarPanel.End
        const rect = bar.islandRect(lane, page.open === "center" ? 0 : 1)
        if (rect === null)
            return
        island.lane = page.open === "center" ? LiveIsland.Center : LiveIsland.End
        island.origin = Qt.rect(rect.x, rect.y + bar.y, rect.width, rect.height)
        island.home = page.open
        island.show(page.open === "center" ? "music" : "controls")
    }

    onOpenChanged: settle.restart()
    onWidthChanged: settle.restart()
    Component.onCompleted: settle.restart()

    // The bar lays its islands out first; the open island starts from where they are.
    Timer {
        id: settle
        interval: 0
        onTriggered: page.apply()
    }

    Component {
        id: placeholder
        Item {
            implicitHeight: 96
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: I18n.t("gallery-island-placeholder")
                color: Theme.color.island.muted
                font.family: Theme.type.family.sans
                font.pixelSize: Theme.type.size.body
            }
        }
    }

    QtObject {
        id: sections
        readonly property var order: ["controls", "volume", "music", "notifications", "timer", "system", "agents"]
        readonly property var entries: ({
            controls: { name: I18n.t("gallery-island-controls"), home: "end", icon: "sliders-horizontal", content: placeholder },
            volume: { name: I18n.t("gallery-island-volume"), home: "end", icon: "volume-2", content: placeholder },
            music: { name: I18n.t("gallery-island-music"), home: "center", icon: "music", content: placeholder },
            notifications: { name: I18n.t("gallery-island-notifications"), home: "notifications", icon: "bell", content: placeholder },
            timer: { name: I18n.t("gallery-island-timer"), home: "center", icon: "timer", content: placeholder },
            system: { name: I18n.t("gallery-island-system"), home: "end", icon: "gauge", content: placeholder },
            agents: { name: I18n.t("gallery-island-agents"), home: "agents", icon: "bot", content: placeholder }
        })
    }

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: page.backdrop === "white" ? "#FFFFFF" : page.backdrop === "black" ? "#000000" : "#2F4468" }
            GradientStop { position: 1; color: page.backdrop === "white" ? "#FFFFFF" : page.backdrop === "black" ? "#000000" : "#D98C73" }
        }
    }

    BarDemo {
        id: bar
        width: parent.width
        kind: BarPanel.Islands
    }

    LiveIsland {
        id: island
        anchors.fill: parent
        registry: sections
        present: ({ center: true, end: true, agents: true })
        accessibleName: I18n.t("gallery-island-name")
    }
}
