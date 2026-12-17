import QtQuick
import Rachi.Ui

// D-007: the sections the shell has, registered once: "controls" and "volume" (the sound of programs; the
// general volume is a control), both at home in the end island
// and both over the sources of the bar (`sources`). Their names follow the catalog. The section "system" is
// not here yet: the shell has no source for the load of the machine.
IslandSections {
    id: sections

    property var sources: null
    readonly property var names: ({
        controls: I18n.t("island-controls-name"),
        volume: I18n.t("island-sound-name")
    })

    onNamesChanged: {
        rename("controls", names.controls)
        rename("volume", names.volume)
    }

    property Component controls: Component {
        ControlsSection { sources: sections.sources }
    }
    property Component sound: Component {
        SoundSection { sources: sections.sources }
    }

    Component.onCompleted: {
        register("controls", names.controls, "sliders-horizontal", "end", controls)
        register("volume", names.volume, "volume-2", "end", sound)
        console.info("island: the sections are", order.join(", "))
    }
}
