import QtQuick
import Quickshell
import Quickshell.Wayland
import Rachi.Shell.Bar
import Rachi.Shell.I18n
import Rachi.Shell.Plugins
import Rachi.Shell.Sources
import Rachi.Shell.Surfaces
import Rachi.Shell.Theme

// The shell (M9): the bar on every output (T57) over one empty layer-shell surface per output, which draws
// nothing and takes no input (the place of the desktop, T36). `ThemeHost` fills the `Theme` singleton of
// `Rachi.Ui` from the checked theme (T53) before anything reads it; without a theme the shell ends instead of
// drawing with unset tokens. `I18nHost` fills the `I18n` singleton with the catalog of the user's language
// (T54); without a catalog a text is shown as its id and the shell runs on. `PluginHost` loads the QML of the
// enabled plugins (T37). `BarSettings` asks once how the bar looks and where the daemons serve; `BarSources`
// holds the data of the modules; a `BarOnOutput` per screen asks `SurfaceHost` for the bar surface, comes with
// its output and goes with it. The bars wait for the theme and for the settings, so a bar is placed once.
// `ShellSections` is the registry of what an island of the bar can open (D-007): the controls and the sound
// of programs, both in the end island.
ShellRoot {
    ThemeHost {
        id: theme
        command: ["rachi", "theme", "show", "--json"]
    }

    I18nHost {
        command: ["rachi", "i18n", "show", "--json"]
    }

    PluginHost {
        command: ["rachi", "plugin", "loads", "--json"]
    }

    SurfaceHost {}

    BarSettings {
        id: settings
        command: ["rachi", "bar", "show", "--json"]
    }

    BarSources {
        id: barSources
        sockets: settings.sockets
        placement: settings.notifications
    }

    // D-007: the sections the islands open, over the same sources as the bar.
    ShellSections {
        id: islandSections
        sources: barSources
    }

    Variants {
        model: Quickshell.screens

        BarOnOutput {
            required property var modelData
            sections: islandSections

            output: modelData
            hold: theme.generation === 0 || !settings.answered
            sources: barSources
            preset: settings.preset
            density: settings.density
            position: settings.position
            islands: settings.islands
            notifications: settings.notifications
            lanes: settings.lanesFor(modelData.name)
            background: settings.background
            backgroundOpacity: settings.opacity
        }
    }

    Variants {
        model: Quickshell.screens

        PanelWindow {
            required property var modelData

            screen: modelData
            color: "transparent"
            exclusionMode: ExclusionMode.Ignore
            mask: Region {}
            WlrLayershell.layer: WlrLayer.Background
            WlrLayershell.namespace: "rachi-shell"
            anchors {
                top: true
                bottom: true
                left: true
                right: true
            }
        }
    }
}
