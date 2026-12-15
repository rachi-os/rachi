import QtQuick
import Quickshell
import Quickshell.Wayland

// PLACEHOLDER of the shell (M9 T36): one empty layer-shell surface per output, nothing drawn and no input taken.
// The design comes with the owner. The plugin host (T37) fills it; the adapter `Rachi.Shell.Ipc` is not used yet.
ShellRoot {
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
