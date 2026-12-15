import QtQuick
import Quickshell
import Quickshell.Wayland

// Run by the VM scenario `ui_frame_budget` (crates/rachi-vmtest/tests/frame.rs) in the session of the guest:
// the probe item on a layer of its own over the whole output, clicked by the machine's pointer.
ShellRoot {
    PanelWindow {
        color: "#000000"
        exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "rachi-frame-probe"

        anchors {
            top: true
            bottom: true
            left: true
            right: true
        }

        FrameProbe {
            anchors.fill: parent
            onMeasured: line => console.log("PROBE " + line)
        }
    }
}
