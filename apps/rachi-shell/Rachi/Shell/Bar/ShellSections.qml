import QtQuick
import Rachi.Ui

// D-007: the sections the shell has, registered once: "controls" and "volume" (the sound of programs; the
// general volume is a control), both at home in the end island, "music" and "timer", at home in the central
// island (the button of "music" stands under it), "agents", at home in the agents island, and "system" (the
// readings of the machine, 05.12), the third of the end island, "notifications" (the history, T63), at home
// in the notifications island, "alert", the one notification the centre opens into, and "toasts", the
// stack the notifications island opens into (neither has a round button: the shell opens them). All are over the sources of the bar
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
        system: I18n.t("island-system-name"),
        notifications: I18n.t("island-notify-name"),
        alert: I18n.t("island-alert-name"),
        toasts: I18n.t("island-toasts-name")
    })

    onNamesChanged: {
        rename("controls", names.controls)
        rename("volume", names.volume)
        rename("music", names.music)
        rename("timer", names.timer)
        rename("agents", names.agents)
        rename("system", names.system)
        rename("notifications", names.notifications)
        rename("alert", names.alert)
        rename("toasts", names.toasts)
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

    property Component notifications: Component {
        NotificationsSection { sources: sections.sources }
    }

    property Component alert: Component {
        AlertSection { sources: sections.sources }
    }

    property Component toasts: Component {
        ToastsSection { sources: sections.sources }
    }

    Component.onCompleted: {
        register("controls", names.controls, "sliders-horizontal", "end", controls)
        register("volume", names.volume, "volume-2", "end", sound)
        register("music", names.music, "music", "center", music, true)
        register("timer", names.timer, "timer", "center", timer)
        register("agents", names.agents, "bot", "agents", agents)
        register("system", names.system, "gauge", "end", system)
        register("notifications", names.notifications, "bell", "notifications", notifications)
        register("alert", names.alert, "bell", "center", alert, false, true)
        register("toasts", names.toasts, "bell", "notifications", toasts, false, true)
        console.info("island: the sections are", order.join(", "))
    }
}
