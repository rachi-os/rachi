import QtQuick
import Rachi.Ui

// The battery: `percent` (0 to 100) and `charging` of the battery source. A machine without a battery has
// a source that is not available, and no module.
BarEntry {
    readonly property bool valid: live && Number.isFinite(source.percent)
    readonly property int percent: valid ? Math.round(source.percent) : 0
    readonly property bool charging: valid && source.charging === true
    readonly property string number: Number(percent).toLocaleString(Qt.locale(I18n.language), "f", 0)

    shown: valid
    icon: charging ? "battery-charging" : percent <= 20 ? "battery-low" : percent >= 95 ? "battery-full" : "battery-medium"
    ink: !charging && percent <= 10 ? inks.danger : inks.secondary
    label: I18n.t("bar-percent", { percent: number })
    accessibleName: I18n.t(charging ? "bar-battery-charging-name" : "bar-battery-name", { percent: number })
}
