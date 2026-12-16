import QtQuick
import Rachi.Ui

// The keyboard layout in force: the short label the layout source gives (`short`, such as `RU`).
BarEntry {
    readonly property bool valid: live && typeof source.short === "string" && source.short !== ""

    shown: valid
    label: valid ? source.short : ""
    accessibleName: I18n.t("bar-layout-name", { layout: label })
}
