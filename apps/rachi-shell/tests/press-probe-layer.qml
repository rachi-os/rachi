import QtQuick
import Quickshell
import Quickshell.Wayland

// TEST ONLY, never packaged. Run by the VM scenario of the island (crates/rachi-vmtest/tests/surfaces.rs)
// when a press on the bar opened nothing: a strip on the layer of the bar, along the lower edge of every
// output, built like an island of `BarPanel` (a `TapHandler` on the panel, a `MouseArea` over it). It writes
// one line for everything the pointer does to it, so the reader sees whether a press of the machine's
// pointer reaches an item of Quickshell on a layer surface at all.
ShellRoot {
    Variants {
        model: Quickshell.screens

        PanelWindow {
            id: strip

            required property var modelData

            function said(what) {
                console.log("PRESS-PROBE " + strip.modelData.name + " " + what)
            }

            screen: modelData
            color: "#000000"
            implicitHeight: 40
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Top
            WlrLayershell.namespace: "rachi-press-probe"

            anchors {
                bottom: true
                left: true
                right: true
            }

            Item {
                anchors.fill: parent

                TapHandler {
                    onPressedChanged: strip.said("handler pressed " + pressed)
                    onTapped: strip.said("handler tapped")
                }

                MouseArea {
                    anchors.fill: parent
                    hoverEnabled: true
                    onEntered: strip.said("area entered")
                    onExited: strip.said("area exited")
                    onPressed: mouse => strip.said("area pressed at " + mouse.x + "," + mouse.y)
                    onReleased: strip.said("area released")
                    onClicked: strip.said("area clicked")
                    onCanceled: strip.said("area canceled")
                }
            }
        }
    }
}
