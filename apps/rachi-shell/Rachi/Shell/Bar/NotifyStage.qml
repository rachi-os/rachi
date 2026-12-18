import QtQml

// T63, placement through the centre (owner, 2026-12-18): a notification that pops and has actions, or is
// critical, opens the central island into its card (the section "alert") instead of a line on the face.
// Only the latest one is shown: a newer one takes the place of the earlier, which stays in the history; a
// critical one is not taken over by one that is not. A normal one stays `stay` (6 s) while it is shown, and
// its time stops while the pointer is over it (`hovered`); a critical one stays until it is answered. An
// answer, a close, or the program taking it back ends it (`gone`); its time at the daemon ending does not. `shown` is the card, or null; `places`
// is how many outputs show it now: the time runs only while one does, so a card that waits for an island
// the user opened himself is not used up meanwhile. `done()` is what the end of the time calls.
QtObject {
    id: stage

    property var notify: null
    property string placement: "center"
    property int stay: 6000
    property bool ticking: true
    property bool hovered: false
    property int places: 0
    property var shown: null
    readonly property bool running: shown !== null && shown.urgency !== "critical" && places > 0 && !hovered

    function wants(item, pops) {
        return placement === "center" && pops && (item.urgency === "critical" || item.actions.length > 0)
    }

    function take(item) {
        if (shown !== null && shown.urgency === "critical" && item.urgency !== "critical")
            return
        shown = item
        clock.interval = stay
        if (running && ticking)
            clock.restart()
    }

    function done() {
        clock.stop()
        shown = null
    }

    onRunningChanged: {
        if (running && ticking)
            clock.start()
        else
            clock.stop()
    }

    property Connections notices: Connections {
        target: stage.notify
        ignoreUnknownSignals: true
        function onArrived(item, pops) {
            if (stage.wants(item, pops))
                stage.take(item)
        }
        function onGone(id, kept) {
            if (!kept && stage.shown !== null && stage.shown.id === id)
                stage.done()
        }
    }

    property Timer clock: Timer {
        onTriggered: stage.done()
    }
}
