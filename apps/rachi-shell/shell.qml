import QtQuick
import Quickshell
import Quickshell.Wayland
import Rachi.Shell.Plugins
import Rachi.Shell.Theme

// PLACEHOLDER of the shell (M9 T36): one empty layer-shell surface per output, nothing drawn and no input taken.
// The design comes with the owner. `PluginHost` loads the QML of the enabled plugins (M9 T37); the adapter
// `Rachi.Shell.Ipc` is not used yet. `ThemeHost` fills the `Theme` singleton of `Rachi.Ui` from the checked theme
// (M9 T53) before anything reads it; without a theme the shell ends instead of drawing with unset tokens.
ShellRoot {
    ThemeHost {
        command: ["rachi", "theme", "show", "--json"]
    }

    PluginHost {
        command: ["rachi", "plugin", "loads", "--json"]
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
