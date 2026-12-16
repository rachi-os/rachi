import QtQuick
import Rachi.Ui

// The limit of the AI agent account in use: `name`, `percent` used (0 to 100) and `resetsAt` (milliseconds
// of the epoch, or nothing when unknown) of the agents source. `Usage` is the share, `Reset` the time left
// until the limit starts again, counted from the clock source, so it moves once a minute and never by a
// timer of its own. Without an account the source is not available and there is no module.
BarEntry {
    id: module

    enum Part { Usage, Reset }

    property int part: AgentsModule.Usage
    property var clock: null
    readonly property bool valid: live && typeof source.name === "string" && source.name !== "" && Number.isFinite(source.percent)
    readonly property bool timed: valid && Number.isFinite(source.resetsAt) && clock !== null && typeof clock === "object"
        && clock.available === true && clock.now instanceof Date && !isNaN(clock.now.getTime())
    readonly property real minutesLeft: timed ? Math.floor((source.resetsAt - clock.now.getTime()) / 60000) : 0
    readonly property int days: Math.floor(minutesLeft / 1440)
    readonly property int hours: Math.floor(minutesLeft % 1440 / 60)
    readonly property int minutes: minutesLeft % 60
    readonly property string number: Number(valid ? Math.round(source.percent) : 0).toLocaleString(Qt.locale(I18n.language), "f", 0)
    readonly property string remaining: days > 0 ? I18n.t("bar-agents-reset-days", { days: days, hours: hours })
        : I18n.t("bar-agents-reset-hours", { hours: hours, minutes: minutes })

    shown: part === AgentsModule.Usage ? valid : timed && minutesLeft > 0
    icon: part === AgentsModule.Usage ? "bot" : ""
    ink: part === AgentsModule.Usage ? inks.secondary : inks.muted
    label: !valid ? "" : part === AgentsModule.Usage ? I18n.t("bar-agents-usage", { agent: source.name, percent: number }) : remaining
    accessibleName: !valid ? "" : part === AgentsModule.Usage ? I18n.t("bar-agents-name", { agent: source.name, percent: number }) : remaining
}
