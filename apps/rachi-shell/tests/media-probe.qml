import QtQml
import Quickshell
import Rachi.Shell.Sources

// Run by tools/rachi/tests/shell_media.rs under Quickshell (offscreen): the media source of the bar over the
// session bus the test gives, where a fake MPRIS player stands. One PROBE line per change of what the source
// says, and one per whole second of the position. `RACHI_PROBE_WATCH` counts one watcher in, as an open
// section "music" does. The player asks for a command of the source through the title of its track
// (`ask:next`): the test has no other way in. Opens no window.
ShellRoot {
    id: root

    MediaSource {
        id: media
        watchers: (Quickshell.env("RACHI_PROBE_WATCH") || "") !== "" ? 1 : 0
    }

    readonly property string said: [media.has, media.playing, media.title, media.artist, media.art, media.length,
        media.shuffle, media.canToggle, media.canNext, media.canPrevious, media.canShuffle, media.queue].join("|")
    readonly property real second: Math.floor(media.position)
    readonly property string asked: media.title

    function ask(wanted) {
        if (wanted === "ask:toggle")
            media.toggle()
        else if (wanted === "ask:next")
            media.next()
        else if (wanted === "ask:previous")
            media.previous()
        else if (wanted === "ask:shuffle")
            media.setShuffle(true)
    }

    onSaidChanged: console.log("PROBE media " + said)
    onSecondChanged: console.log("PROBE position " + second)
    onAskedChanged: ask(asked)
    Component.onCompleted: console.log("PROBE media " + said)
}
