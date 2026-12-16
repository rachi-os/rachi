import QtQuick
import Rachi.Ui

// The volume of the output in use: `percent` (0 and up; above 100 is amplified) and `muted` of the volume
// source.
BarEntry {
    readonly property bool valid: live && Number.isFinite(source.percent)
    readonly property bool muted: valid && source.muted === true
    readonly property string number: Number(valid ? Math.round(source.percent) : 0).toLocaleString(Qt.locale(I18n.language), "f", 0)

    shown: valid
    icon: muted ? "volume-x" : "volume-2"
    ink: muted ? inks.muted : inks.secondary
    label: I18n.t("bar-percent", { percent: number })
    accessibleName: muted ? I18n.t("bar-volume-muted-name") : I18n.t("bar-volume-name", { percent: number })
}
