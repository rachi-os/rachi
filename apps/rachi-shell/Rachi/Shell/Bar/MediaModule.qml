import QtQuick
import Rachi.Ui

// What plays now, on the resting face of the central island (D-007): present only while something plays
// (`playing`, `title` of the media source). Before the time, the cover the player gives (`art`: a local
// file, see the source), or the note while there is none; after it, the bars, which move with the music and
// step aside (`aside`) for the time a timer has left. The title is in the section "music" and in the name
// of the cover; the bars are a picture of the same thing and say nothing of their own.
BarEntry {
    id: module

    enum Part { Cover, Bars }

    property int part: MediaModule.Cover
    property bool aside: false
    readonly property bool valid: live && source.playing === true && typeof source.title === "string" && source.title !== ""
    readonly property string art: valid && part === MediaModule.Cover && typeof source.art === "string" ? source.art : ""
    readonly property bool pictured: cover.status === Image.Ready
    readonly property bool moving: bars.moving
    readonly property real side: Theme.component.icon.size.m

    shown: valid && !(part === MediaModule.Bars && aside)
    icon: part === MediaModule.Cover && !pictured ? "music" : ""
    ink: part === MediaModule.Cover ? inks.muted : inks.accent
    implicitWidth: part === MediaModule.Bars ? bars.width : side
    implicitHeight: side
    accessibleName: valid ? I18n.t("bar-media-name", { title: source.title }) : ""
    Accessible.ignored: part === MediaModule.Bars

    Image {
        id: cover

        anchors.fill: parent
        source: module.art
        sourceSize.width: module.side
        sourceSize.height: module.side
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        visible: module.pictured
    }

    MusicBars {
        id: bars

        anchors.verticalCenter: parent.verticalCenter
        visible: module.shown && module.part === MediaModule.Bars
        playing: module.valid
        ink: module.ink
    }
}
