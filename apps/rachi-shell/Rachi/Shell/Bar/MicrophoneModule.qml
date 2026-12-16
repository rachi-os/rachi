import QtQuick
import Rachi.Ui

// The microphone in use: present only while some program records (`active` of the microphone source), so
// its red mark means something (D-006).
BarEntry {
    shown: live && source.active === true
    icon: "mic"
    ink: inks.danger
    accessibleName: I18n.t("bar-microphone-name")
}
