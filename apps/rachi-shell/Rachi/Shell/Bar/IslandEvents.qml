import QtQml

// The events of the central island (D-007, ADR-0067 p. 3): the island shows one for a short time on its
// resting face and returns. One event at a time, in the order they came; an event of a kind that is shown
// or waits takes the place of the earlier one of that kind (a level that goes on changing is one event).
// An open island is not interrupted: while `held`, nothing is shown, an event that only passes (`passing`:
// a level) is dropped and the others wait; an island that opens takes the event on the face away.
//
// An event is an object: `kind`, `icon`, `title` and `detail` (or `level`, 0 to 100, with `number` as its
// text; -1 without a level), `name` for assistive technology, `section` a press on the island opens ("" for
// the usual one), `passing`, `alarm`, and `stay` when it has a time of its own (a notification: 4 s). `stay`
// of the queue is how long the others are shown; `done()` is what the end of that time calls, and what a test
// calls with `ticking` off. `withdraw(kind)` takes an event that no longer holds off the face or the queue.
QtObject {
    id: events

    property bool held: false
    property int stay: 0
    property bool ticking: true
    property var current: null
    property var waiting: []
    // The kinds of `waiting`, in the same order.
    property var kinds: []
    readonly property bool showing: current !== null

    function raise(event) {
        if (event === null || typeof event !== "object" || typeof event.kind !== "string")
            return
        if (held && event.passing === true)
            return
        if (!held && (current === null || current.kind === event.kind))
            show(event)
        else
            keep(event)
    }

    function show(event) {
        // One line per event for the journal; a level that goes on changing is said once.
        if (current === null || current.kind !== event.kind)
            console.info("island: the event", event.kind, "is shown")
        current = event
        clock.interval = typeof event.stay === "number" && event.stay > 0 ? event.stay : events.stay
        if (ticking)
            clock.restart()
    }

    function keep(event) {
        const place = kinds.indexOf(event.kind)
        if (place < 0) {
            waiting = waiting.concat([event])
            kinds = kinds.concat([event.kind])
            return
        }
        const changed = waiting.slice()
        changed[place] = event
        waiting = changed
    }

    // The next one takes the place at once: the face does not show between two events.
    function done() {
        clock.stop()
        if (held || waiting.length === 0)
            current = null
        else
            take()
    }

    function withdraw(kind) {
        const place = kinds.indexOf(kind)
        if (place >= 0) {
            const left = waiting.slice()
            const named = kinds.slice()
            left.splice(place, 1)
            named.splice(place, 1)
            waiting = left
            kinds = named
        }
        if (current !== null && current.kind === kind)
            done()
    }

    function advance() {
        if (!held && current === null && waiting.length > 0)
            take()
    }

    function take() {
        const event = waiting[0]
        waiting = waiting.slice(1)
        kinds = kinds.slice(1)
        show(event)
    }

    onHeldChanged: {
        if (!held) {
            advance()
            return
        }
        clock.stop()
        current = null
    }

    property Timer clock: Timer {
        onTriggered: events.done()
    }
}
