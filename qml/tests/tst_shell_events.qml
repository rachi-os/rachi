import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// The events of the central island (D-007): the queue (one event at a time, an open island is not
// interrupted), what the sources of today raise, and the face of an event. The queue is told that the time
// of an event is over by the test (`done`), so nothing here waits for it.
TestCase {
    id: runner
    name: "shell_events"
    when: windowShown
    visible: true
    width: 560
    height: 200

    ThemeFixture { id: theme }

    ShellBar.IslandEvents {
        id: queue
        ticking: false
        onCurrentChanged: if (current === null) runner.rests += 1
    }

    // How often the queue gave the face back.
    property int rests: 0

    QtObject { id: timerData; property bool available: true; property bool ended: false }
    QtObject { id: volumeData; property bool available: true; property real percent: 45; property bool muted: false }
    QtObject { id: batteryData; property bool available: true; property real percent: 50; property bool charging: false }
    QtObject {
        id: bluetoothData
        property bool available: true
        signal joined(string name, string kind, int charge)
    }
    QtObject {
        id: fixed
        property var bluetooth: bluetoothData
        property var timer: timerData
        property var volume: volumeData
        property var battery: batteryData
    }

    ShellBar.ShellEvents {
        id: watch
        ticking: false
        sources: fixed
    }

    ShellBar.EventModule {
        id: face
        textSize: Theme.type.size.body
    }

    function event(kind, passing) {
        return { kind: kind, icon: "timer", title: kind, detail: "", level: -1, number: "", name: kind, section: "", passing: passing === true, alarm: false }
    }

    function kindOf(found) {
        return found === null ? "" : found.kind
    }

    function init() {
        queue.held = false
        while (queue.showing)
            queue.done()
        watch.held = false
        while (watch.showing)
            watch.done()
        tryVerify(() => watch.settled)
    }

    function test_one_event_at_a_time_in_order() {
        queue.raise(event("first"))
        queue.raise(event("second"))
        queue.raise(event("third"))
        compare(kindOf(queue.current), "first")
        rests = 0
        queue.done()
        compare(kindOf(queue.current), "second")
        queue.done()
        compare(kindOf(queue.current), "third")
        compare(rests, 0, "the face does not flash between two events")
        queue.done()
        verify(!queue.showing, "the island returns to its face")
        compare(rests, 1)
    }

    function test_the_same_kind_takes_the_place_of_its_earlier_event() {
        const louder = event("volume", true)
        louder.title = "louder"
        queue.raise(event("volume", true))
        queue.raise(louder)
        compare(queue.current.title, "louder", "shown at once, in place")
        compare(queue.waiting.length, 0)
        queue.raise(event("timer"))
        const later = event("timer")
        later.title = "later"
        queue.raise(later)
        compare(queue.waiting.length, 1, "one waiting event of a kind")
        queue.done()
        compare(queue.current.title, "later")
    }

    function test_an_open_island_is_not_interrupted() {
        queue.held = true
        queue.raise(event("volume", true))
        queue.raise(event("timer"))
        verify(!queue.showing, "nothing is shown while an island is open")
        compare(queue.waiting.length, 1, "a passing event is dropped, the other waits")
        queue.held = false
        compare(kindOf(queue.current), "timer", "shown once the island is closed")
        queue.held = true
        verify(!queue.showing, "an island that opens takes the event away")
        queue.held = false
        verify(!queue.showing, "and it does not come back")
    }

    function test_the_time_of_an_event_runs_out() {
        queue.ticking = true
        queue.stay = 50
        queue.raise(event("first"))
        verify(queue.showing)
        tryVerify(() => !queue.showing, 2000)
        queue.ticking = false
    }

    function test_the_end_of_the_timer_is_an_event() {
        timerData.ended = true
        compare(kindOf(watch.current), "timer")
        compare(watch.current.section, "timer", "a press on the island opens the timer")
        verify(watch.current.passing !== true)
        timerData.ended = false
    }

    function test_a_change_of_volume_is_a_passing_event_with_a_level() {
        volumeData.percent = 55
        compare(kindOf(watch.current), "volume")
        compare(watch.current.level, 55)
        compare(watch.current.passing, true)
        compare(watch.current.icon, "volume-2")
        volumeData.muted = true
        compare(watch.current.icon, "volume-x", "muting is said in place")
        volumeData.muted = false
        volumeData.percent = 45
    }

    function test_charging_and_a_low_battery_are_events() {
        batteryData.charging = true
        compare(kindOf(watch.current), "charging")
        watch.done()
        batteryData.charging = false
        verify(!watch.showing, "the end of charging is no event")
        batteryData.percent = 21
        verify(!watch.showing)
        batteryData.percent = 20
        compare(kindOf(watch.current), "battery-low")
        compare(watch.current.alarm, true)
        watch.done()
        batteryData.percent = 19
        verify(!watch.showing, "said once, when the level is crossed")
        batteryData.percent = 50
    }

    function test_a_device_that_was_connected_is_an_event_data() {
        return [
            { tag: "headphones", kind: "headphones", charge: 80, icon: "headphones", detail: "80%" },
            { tag: "keyboard", kind: "keyboard", charge: -1, icon: "keyboard", detail: "connected" },
            { tag: "mouse", kind: "mouse", charge: -1, icon: "mouse", detail: "connected" },
            { tag: "anything else", kind: "generic", charge: -1, icon: "bluetooth", detail: "connected" },
            { tag: "a kind nobody knows", kind: "toaster", charge: -1, icon: "bluetooth", detail: "connected" }
        ]
    }

    function test_a_device_that_was_connected_is_an_event(data) {
        I18n.plurals = ({})
        I18n.catalog = ({ "bar-percent": "{ $percent }%", "bar-event-device-detail": "connected" })
        I18n.language = "en"
        bluetoothData.joined("Buds", data.kind, data.charge)
        compare(kindOf(watch.current), "device")
        compare(watch.current.icon, data.icon)
        compare(watch.current.title, "Buds")
        compare(watch.current.detail, data.detail)
        compare(watch.current.name, "Buds, " + data.detail)
        verify(watch.current.passing !== true, "it waits for an open island to close")
        compare(watch.current.section, "")
        I18n.catalog = ({})
    }

    function test_a_source_that_appears_raises_nothing() {
        fixed.volume = null
        volumeData.percent = 80
        volumeData.muted = true
        fixed.volume = volumeData
        tryVerify(() => watch.settled)
        verify(!watch.showing, "the first reading of a source is not a change")
        volumeData.muted = false
        volumeData.percent = 45
        watch.done()
    }

    function test_the_face_of_an_event() {
        compare(face.width, 0, "no event, no place")
        const level = event("volume", true)
        level.level = 50
        level.number = "50%"
        face.event = level
        const track = findChild(face, "track")
        const fill = findChild(face, "fill")
        verify(track.visible)
        compare(track.width, Theme.component.island.tileHeight + Theme.component.island.closeSize, "110 px of the mockup")
        compare(fill.width, track.width / 2)
        const wide = face.width
        level.number = "100%"
        face.event = level
        compare(face.width, wide, "the width does not follow the digits")
        const said = event("timer")
        said.title = "Timer"
        said.detail = "time is up"
        face.event = said
        verify(!findChild(face, "track").visible)
        compare(findChild(face, "title").text, "Timer")
        compare(findChild(face, "detail").text, "time is up")
        compare(face.Accessible.name, "timer")
        face.event = null
        compare(face.width, 0)
    }
}
