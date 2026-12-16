import QtQuick
import Rachi.Ui

// What plays now: present only while something plays (`playing`, `title`, `artist` of the media source). A
// long title is cut, it never widens the bar past `maxLabelWidth`.
BarEntry {
    readonly property bool valid: live && source.playing === true && typeof source.title === "string" && source.title !== ""
    readonly property bool credited: valid && typeof source.artist === "string" && source.artist !== ""

    shown: valid
    icon: "pause"
    ink: inks.muted
    maxLabelWidth: textSize * 16
    label: !valid ? "" : credited ? I18n.t("bar-media-label", { artist: source.artist, title: source.title }) : source.title
    accessibleName: valid ? I18n.t("bar-media-name", { title: source.title }) : ""
}
