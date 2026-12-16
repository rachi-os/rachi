import QtQuick
import Rachi.Ui

// The time or the date of the clock source (`now`, a date that changes once a minute), written the way the
// language of the session writes it: the names of days and months come from the locale of `I18n.language`,
// the order of the parts from the catalog (`bar-clock-*-format`). Without a catalog the locale's own short
// form is used, so a time is never drawn as the id of a text.
BarEntry {
    id: module

    enum Part { Time, Date }

    property int part: ClockModule.Time
    readonly property bool valid: live && source.now instanceof Date && !isNaN(source.now.getTime())
    readonly property var locale: Qt.locale(I18n.language)
    readonly property string formatId: part === ClockModule.Time ? "bar-clock-time-format" : "bar-clock-date-format"
    readonly property string format: I18n.t(formatId)
    readonly property string spokenFormat: I18n.t("bar-date-name-format")

    function written(pattern, patternId) {
        if (!valid)
            return ""
        if (pattern !== patternId)
            return source.now.toLocaleString(locale, pattern)
        return part === ClockModule.Time ? source.now.toLocaleTimeString(locale, Locale.ShortFormat)
            : source.now.toLocaleDateString(locale, Locale.ShortFormat)
    }

    shown: valid
    label: written(format, formatId)
    ink: part === ClockModule.Time ? inks.primary : inks.muted
    weight: part === ClockModule.Time ? Theme.type.weight.medium : Theme.type.weight.regular
    accessibleName: part === ClockModule.Time ? I18n.t("bar-clock-name", { time: label })
        : I18n.t("bar-date-name", { date: written(spokenFormat, "bar-date-name-format") })
}
