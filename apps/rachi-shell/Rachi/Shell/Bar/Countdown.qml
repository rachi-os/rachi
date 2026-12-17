import QtQml

// The timer of the shell (D-007, the section "timer"): a countdown of 1 to 30 minutes, a pomodoro of 25, or a
// stopwatch. It lives in the shell, one for every output, so it goes on while the island is closed and ends
// with the shell. `start`, `stop`, `choose(mode)`, `setMinutes`; `text` is what is left (or what has passed,
// for the stopwatch) as minutes and seconds. When the time is up it stops and `ended` stays true until the
// next `stop` or `start`: nothing sounds and nothing is sent. One timer ticks once a second, and only while
// it runs; `at(ms)` is what a tick calls, and what a test calls with `ticking` off. A tick comes a little
// before or after its second, so the time passed is rounded to the nearest one.
QtObject {
    id: countdown

    readonly property bool available: true
    readonly property var modes: ["timer", "pomodoro", "stopwatch"]
    property string mode: "timer"
    property int minutes: 15
    readonly property int least: 1
    readonly property int most: 30
    readonly property int pomodoro: 25
    readonly property int second: 1000
    readonly property int minute: 60
    readonly property int tens: 10
    property bool running: false
    property bool ended: false
    property bool ticking: true
    property real startedAt: 0
    property real now: 0

    readonly property bool counts: mode !== "stopwatch"
    readonly property int span: (mode === "pomodoro" ? pomodoro : minutes) * minute
    readonly property int passed: running ? Math.max(0, Math.round((now - startedAt) / second)) : 0
    readonly property int seconds: ended ? 0 : !counts ? passed : Math.max(0, span - passed)
    readonly property string text: Math.floor(seconds / minute) + ":" + (seconds % minute < tens ? "0" : "") + seconds % minute
    // Something for the resting face of the island to show.
    readonly property bool busy: running || ended

    function choose(wanted) {
        if (!running && modes.indexOf(wanted) >= 0) {
            ended = false
            mode = wanted
        }
    }

    function setMinutes(wanted) {
        if (!running && Number.isFinite(wanted)) {
            ended = false
            minutes = Math.max(least, Math.min(most, Math.round(wanted)))
        }
    }

    function start(from) {
        ended = false
        startedAt = from === undefined ? Date.now() : from
        now = startedAt
        running = true
    }

    function stop() {
        running = false
        ended = false
    }

    function at(time) {
        if (!running)
            return
        now = time
        if (counts && passed >= span) {
            running = false
            ended = true
        }
    }

    property Timer ticker: Timer {
        interval: countdown.second
        repeat: true
        running: countdown.running && countdown.ticking
        onTriggered: countdown.at(Date.now())
    }
}
