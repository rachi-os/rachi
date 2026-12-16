import QtQuick
import Rachi.Ui

// The network: `kind` of the network source is `wifi`, `wired` or `none`; `name` is the name of the Wi-Fi
// network. Only the icon is drawn; the name is for a screen reader.
BarEntry {
    readonly property var icons: ({ wifi: "wifi", wired: "ethernet-port", none: "wifi-off" })
    readonly property var names: ({ wifi: "bar-network-wifi-name", wired: "bar-network-wired-name", none: "bar-network-off-name" })
    readonly property bool valid: live && typeof source.kind === "string" && icons[source.kind] !== undefined

    shown: valid
    icon: valid ? icons[source.kind] : ""
    ink: valid && source.kind === "none" ? inks.muted : inks.secondary
    accessibleName: valid ? I18n.t(names[source.kind], { name: source.name }) : ""
}
