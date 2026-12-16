import QtQml

// The clock source of the bar: `now` changes once a minute, at the minute. One timer, set each time to what
// is left of the minute, so the clock cannot drift and the shell is woken once a minute for it and no more.
QtObject {
    id: clock

    readonly property bool available: true
    property date now: new Date()
    readonly property int minuteMs: 60000

    // Milliseconds from `moment` (of the epoch) to the next whole minute; a whole minute at the minute.
    function untilNextMinute(moment) {
        return minuteMs - moment % minuteMs
    }

    function tick() {
        clock.now = new Date()
        timer.interval = clock.untilNextMinute(clock.now.getTime())
        timer.restart()
    }

    property Timer timer: Timer {
        onTriggered: clock.tick()
    }

    Component.onCompleted: clock.tick()
}
