import QtQml

// T63, the two placements that are not the centre (owner, 2026-12-18): the notifications that pop, as a
// stack. The stack is the daemon's `toasts` (`NotifyList`): the active ones that pop, oldest first.
// `island`: the notifications island opens into a card with the last `room` of them and how many more.
// `cards`: black cards under the bar at the end side, the first `room` and how many wait. The stack is put
// away `stay` (5 s) after the last one popped, unless a critical one is in it (`pinned`): that one stays until
// it is answered. Put away, the notifications stay in the history (one with actions waits there for its
// answer: the daemon does not expire it). `done()` puts the stack away until the next one pops: the time
// ended, the user closed it or opened the history.
QtObject {
    id: toasts

    property var notify: null
    property string placement: "center"
    property int room: 3
    property int stay: 5000
    property bool ticking: true
    property bool quiet: false
    readonly property bool wanted: placement === "island" || placement === "cards"
    readonly property var stack: notify !== null && wanted && !quiet ? notify.toasts : []
    readonly property var drawn: placement === "island" ? stack.slice(Math.max(0, stack.length - room)) : stack.slice(0, room)
    readonly property int more: Math.max(0, stack.length - room)
    readonly property bool showing: stack.length > 0

    function done() {
        clock.stop()
        quiet = true
    }

    // What the clock calls, and a test with `ticking` off.
    function lapse() {
        if (notify === null || !notify.pinned)
            done()
    }

    function wind() {
        if (ticking)
            clock.restart()
    }

    onPlacementChanged: done()

    property Connections notices: Connections {
        target: toasts.notify
        ignoreUnknownSignals: true
        function onArrived(item, pops) {
            if (!pops)
                return
            toasts.quiet = false
            toasts.wind()
        }
        function onPinnedChanged() {
            if (!toasts.notify.pinned && toasts.showing)
                toasts.wind()
        }
    }

    property Timer clock: Timer {
        interval: toasts.stay
        onTriggered: toasts.lapse()
    }
}
