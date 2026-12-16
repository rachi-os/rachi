import QtQml
import Quickshell.Services.Mpris

// The media source of the bar: the MPRIS player that started to play last (19.1: media is read by the shell).
// `playing`, `title`, `artist`. The players announce their changes; nothing is polled. When that player
// stops while another still plays, the bar shows nothing until a player starts again.
QtObject {
    id: source

    property var player: null
    readonly property bool available: true
    readonly property bool playing: player !== null && player.isPlaying
    readonly property string title: player !== null ? player.trackTitle : ""
    readonly property string artist: player !== null ? player.trackArtist : ""

    property Instantiator players: Instantiator {
        model: Mpris.players
        delegate: QtObject {
            required property var modelData
            readonly property bool plays: modelData.isPlaying

            function follow() {
                if (plays)
                    source.player = modelData
                else if (source.player === modelData)
                    source.player = null
            }

            onPlaysChanged: follow()
            Component.onCompleted: follow()
            Component.onDestruction: if (source.player === modelData) source.player = null
        }
    }
}
