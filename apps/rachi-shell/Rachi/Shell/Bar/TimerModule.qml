import QtQuick
import Rachi.Ui

// What the timer of the shell has left, on the resting face of the central island (D-007): present while
// the countdown runs, and after its time is up until it is stopped (`busy`, `text`, `mode`, `ended` of the
// timer source). The stopwatch shows what has passed.
BarEntry {
    readonly property bool valid: live && source.busy === true && typeof source.text === "string"

    shown: valid
    icon: "timer"
    ink: inks.accent
    weight: Theme.type.weight.medium
    label: valid ? source.text : ""
    accessibleName: !valid ? "" : source.ended === true ? I18n.t("bar-timer-ended-name")
        : source.mode === "stopwatch" ? I18n.t("bar-stopwatch-name", { time: source.text })
        : I18n.t("bar-timer-name", { time: source.text })
}
