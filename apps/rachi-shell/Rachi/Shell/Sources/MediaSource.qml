import QtQml
import Quickshell.Services.Mpris

// The media source of the bar and of the section "music": MPRIS (19.1: media is read by the shell). `player`
// is the player that started to play last, while it plays: `playing`, `title`, `artist` are what the bar
// shows, and when that player stops while another still plays the bar shows nothing until a player starts
// again. `shown` is the player the section controls: the same one, kept after it paused, until it goes or
// another one starts. Of it: `has`, `art` (the cover, only when the player names a file of this machine:
// nothing is fetched from a network), `position` and `length` in seconds (not a number when
// the player does not say), `shuffle`, and what it can do (`canToggle`, `canNext`, `canPrevious`,
// `canShuffle`); `toggle()`, `next()`, `previous()`, `setShuffle(on)` ask it. `queue` is false: MPRIS gives
// this source no track list. The players announce their changes, except the position: it is read once a
// second, and only while something watches (`watchers` above 0: an open section) and the player plays.
QtObject {
    id: source

    property var player: null
    property var shown: null
    property int watchers: 0
    readonly property bool available: true
    readonly property bool playing: player !== null && player.isPlaying
    readonly property string title: shown !== null ? shown.trackTitle : ""
    readonly property string artist: shown !== null ? shown.trackArtist : ""
    readonly property bool has: shown !== null
    // Where a file of this machine is, as a URL: the root of the files, seen from this file, which is one.
    readonly property string local: String(Qt.resolvedUrl("/"))
    readonly property string picture: shown !== null && typeof shown.trackArtUrl === "string" ? shown.trackArtUrl : ""
    readonly property string art: picture.indexOf(local) === 0 ? picture : ""
    readonly property real position: shown !== null && shown.positionSupported ? shown.position : NaN
    readonly property real length: shown !== null && shown.lengthSupported ? shown.length : NaN
    readonly property bool shuffle: shown !== null && shown.shuffleSupported && shown.shuffle
    readonly property bool canShuffle: shown !== null && shown.shuffleSupported && shown.canControl
    readonly property bool canToggle: shown !== null && shown.canTogglePlaying
    readonly property bool canNext: shown !== null && shown.canGoNext
    readonly property bool canPrevious: shown !== null && shown.canGoPrevious
    readonly property bool queue: false
    readonly property int second: 1000

    function toggle() {
        if (canToggle)
            shown.togglePlaying()
    }

    function next() {
        if (canNext)
            shown.next()
    }

    function previous() {
        if (canPrevious)
            shown.previous()
    }

    function setShuffle(on) {
        if (canShuffle)
            shown.shuffle = on === true
    }

    // The player does not announce its position while it plays: it is asked to say it again.
    property Timer reader: Timer {
        interval: source.second
        repeat: true
        running: source.watchers > 0 && source.playing && source.shown !== null && source.shown.positionSupported
        onTriggered: source.shown.positionChanged()
    }

    property Instantiator players: Instantiator {
        model: Mpris.players
        delegate: QtObject {
            required property var modelData
            readonly property bool plays: modelData.isPlaying

            function follow() {
                if (plays) {
                    source.player = modelData
                    source.shown = modelData
                } else if (source.player === modelData) {
                    source.player = null
                }
            }

            function leave() {
                if (source.player === modelData)
                    source.player = null
                if (source.shown === modelData)
                    source.shown = null
            }

            onPlaysChanged: follow()
            Component.onCompleted: {
                follow()
                if (source.shown === null)
                    source.shown = modelData
            }
            Component.onDestruction: leave()
        }
    }
}
