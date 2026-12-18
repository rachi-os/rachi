import QtQuick
import Rachi.Ui

// D-007: the sections the shell has, registered once: "controls" and "volume" (the sound of programs; the
// general volume is a control), both at home in the end island, "music" and "timer", at home in the central
// island (the button of "music" stands under it), "agents", at home in the agents island, and "system" (the
// readings of the machine, 05.12), the third of the end island. All are over the sources of the bar
// (`sources`); their names follow the catalog.
IslandSections {
    id: sections

    property var sources: null
    readonly property var names: ({
        controls: I18n.t("island-controls-name"),
        volume: I18n.t("island-sound-name"),
        music: I18n.t("island-music-name"),
        timer: I18n.t("island-timer-name"),
        agents: I18n.t("island-agents-name"),
        system: I18n.t("island-system-name")
    })

    onNamesChanged: {
        rename("controls", names.controls)
        rename("volume", names.volume)
        rename("music", names.music)
        rename("timer", names.timer)
        rename("agents", names.agents)
        rename("system", names.system)
    }

    property Component controls: Component {
        ControlsSection { sources: sections.sources }
    }
    property Component sound: Component {
        SoundSection { sources: sections.sources }
    }

    property Component music: Component {
        MusicSection { sources: sections.sources }
    }
    property Component timer: Component {
        TimerSection { sources: sections.sources }
    }

    property Component agents: Component {
        AgentsSection { sources: sections.sources }
    }

    property Component system: Component {
        SystemSection { sources: sections.sources }
    }

    Component.onCompleted: {
        register("controls", names.controls, "sliders-horizontal", "end", controls)
        register("volume", names.volume, "volume-2", "end", sound)
        register("music", names.music, "music", "center", music, true)
        register("timer", names.timer, "timer", "center", timer)
        register("agents", names.agents, "bot", "agents", agents)
        register("system", names.system, "gauge", "end", system)
        console.info("island: the sections are", order.join(", "))
    }
}
