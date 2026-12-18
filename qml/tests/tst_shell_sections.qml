import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// The sections of the end island (D-007): controls (Wi-Fi, Bluetooth, the general volume) and the sound of
// programs, over fake sources of the shape the real ones have. A control is there only while its source has
// something to control; a press asks the source and changes nothing itself; the section is the same object
// before and after. `ShellSections` registers both with the end island as their home, named from the catalog.
TestCase {
    id: runner
    name: "shell_sections"
    when: windowShown
    visible: true
    width: 400
    height: 400

    ThemeFixture { id: theme }

    property var english: ({})
    property var russian: ({})

    function catalog(language) {
        const text = theme.readText(Qt.resolvedUrl("../../apps/rachi-shell/i18n/" + language + "/shell.ftl"))
        const messages = {}
        for (const line of text.split("\n")) {
            const found = /^([a-z0-9-]+) = (.+)$/.exec(line)
            if (found)
                messages[found[1]] = found[2]
        }
        return messages
    }

    function initTestCase() {
        english = catalog("en")
        russian = catalog("ru")
        compare(Object.keys(russian), Object.keys(english))
    }

    QtObject {
        id: networkFake
        property bool available: true
        property int radios: 1
        property bool wifi: true
        property string name: "Home"
        property var asked: []
        function setWifi(on) { asked = asked.concat([on]) }
    }
    QtObject {
        id: bluetoothFake
        property bool available: true
        property bool enabled: false
        property var asked: []
        function set(on) { asked = asked.concat([on]) }
    }
    QtObject {
        id: notifyFake
        property bool available: true
        property bool dnd: false
        property var asked: []
        function set(on) { asked = asked.concat([on]) }
    }
    QtObject {
        id: volumeFake
        property bool available: true
        property real percent: 45
        property bool muted: false
        property var asked: []
        function set(percent) { asked = asked.concat([percent]) }
    }
    Component {
        id: streamComponent
        QtObject {
            property string name
            property real percent
            property var asked: []
            function set(percent) { asked = asked.concat([percent]) }
        }
    }
    QtObject {
        id: programsFake
        property bool available: true
        property var streams: []
    }
    QtObject {
        id: all
        property var network: networkFake
        property var notify: notifyFake
        property var bluetooth: bluetoothFake
        property var volume: volumeFake
        property var programs: programsFake
    }

    Rtl {
        id: root
        anchors.fill: parent

        ShellBar.ControlsSection {
            id: controls
            width: 352
            sources: all
        }

        ShellBar.SoundSection {
            id: sound
            y: 200
            width: 352
            sources: all
        }
    }

    ShellBar.ShellSections { id: sections; sources: all }

    function init() {
        theme.load("dark", "none")
        I18n.plurals = ({})
        I18n.catalog = english
        I18n.language = "en"
        root.mirrored = false
        controls.sources = all
        networkFake.available = true
        networkFake.radios = 1
        networkFake.wifi = true
        networkFake.name = "Home"
        networkFake.asked = []
        bluetoothFake.available = true
        bluetoothFake.enabled = false
        bluetoothFake.asked = []
        notifyFake.available = true
        notifyFake.dnd = false
        notifyFake.asked = []
        volumeFake.available = true
        volumeFake.percent = 45
        volumeFake.asked = []
        programsFake.available = true
        programsFake.streams = []
        // A column and a row lay their children out before the next frame, not at once.
        wait(20)
    }

    // The streams of a test go before the test ends: a source never lists a stream that is gone.
    function cleanup() {
        programsFake.streams = []
    }

    function test_controls_show_what_the_sources_have() {
        const wifi = findChild(controls, "wifi")
        const blue = findChild(controls, "bluetooth")
        const level = findChild(controls, "volume")
        verify(wifi.visible && blue.visible && level.visible)
        verify(!findChild(controls, "empty").visible)
        compare(wifi.label, "Home")
        verify(wifi.checked)
        compare(wifi.Accessible.name, "Wi-Fi, Home")
        compare(blue.label, "Bluetooth")
        verify(!blue.checked)
        compare(blue.Accessible.name, "Bluetooth")
        compare(level.value, 0.45)
        compare(level.valueText, "45%")
        compare(level.Accessible.name, "Volume")
        verify(controls.implicitHeight > wifi.height + level.height)
        compare(blue.x, wifi.width + 4, "the switches stand in a row")
        networkFake.wifi = false
        networkFake.name = ""
        compare(wifi.label, "Wi-Fi")
        compare(wifi.Accessible.name, "Wi-Fi")
        verify(!wifi.checked)
        I18n.catalog = russian
        I18n.language = "ru"
        compare(level.Accessible.name, "Громкость")
        compare(level.valueText, "45 %")
    }

    function test_right_to_left_puts_the_first_switch_at_the_other_side() {
        const wifi = findChild(controls, "wifi")
        const blue = findChild(controls, "bluetooth")
        const across = item => item.mapToItem(controls, 0, 0).x
        verify(across(wifi) < across(blue))
        root.mirrored = true
        tryVerify(() => across(wifi) > across(blue))
        compare(across(wifi) + wifi.width, controls.width)
    }

    // Do not disturb is there only while the notification daemon answers; a press asks the daemon, and the
    // switch turns when the daemon says so.
    function test_do_not_disturb_follows_the_notification_daemon() {
        const quiet = findChild(controls, "dnd")
        verify(quiet.visible)
        verify(!quiet.checked)
        compare(findChild(quiet, "label").text, "Quiet")
        compare(quiet.Accessible.name, "Do not disturb")
        const across = item => item.mapToItem(controls, 0, 0).x
        verify(across(quiet) > across(findChild(controls, "bluetooth")))
        mouseClick(quiet)
        compare(notifyFake.asked, [true])
        verify(!quiet.checked, "the daemon has not said so yet")
        notifyFake.dnd = true
        verify(quiet.checked)
        mouseClick(quiet)
        compare(notifyFake.asked, [true, false])
        compare(networkFake.asked, [])
        compare(bluetoothFake.asked, [])
        notifyFake.available = false
        verify(!quiet.visible)
        I18n.catalog = russian
        I18n.language = "ru"
        notifyFake.available = true
        compare(findChild(quiet, "label").text, "Тишина")
        compare(quiet.Accessible.name, "Не беспокоить")
    }

    function test_a_press_asks_the_source_and_changes_only_that() {
        const wifi = findChild(controls, "wifi")
        const blue = findChild(controls, "bluetooth")
        const level = findChild(controls, "volume")
        mouseClick(wifi)
        compare(networkFake.asked, [false])
        verify(wifi.checked, "it is on until the source says otherwise")
        compare(bluetoothFake.asked, [])
        compare(volumeFake.asked, [])
        mouseClick(blue)
        compare(bluetoothFake.asked, [true])
        bluetoothFake.enabled = true
        verify(blue.checked)
        compare(findChild(controls, "wifi"), wifi, "the same control, nothing was made again")
        const track = findChild(level, "track")
        const origin = track.mapToItem(level, 0, 0)
        mouseClick(level, origin.x + track.width * 0.75, origin.y + track.height / 2)
        compare(volumeFake.asked.length, 1)
        fuzzyCompare(volumeFake.asked[0], 75, 1)
        compare(level.value, 0.45)
        compare(networkFake.asked, [false])
    }

    function test_what_has_no_source_is_left_out() {
        networkFake.radios = 0
        verify(!findChild(controls, "wifi").visible)
        bluetoothFake.available = false
        verify(!findChild(controls, "bluetooth").visible)
        notifyFake.available = false
        verify(!findChild(controls, "dnd").visible)
        verify(findChild(controls, "volume").visible)
        wait(20)
        compare(controls.implicitHeight, findChild(controls, "volume").height, "the row of switches takes no room")
        volumeFake.available = false
        verify(!findChild(controls, "volume").visible)
        const empty = findChild(controls, "empty")
        verify(empty.visible)
        compare(empty.text, "Nothing to control here yet")
        verify(controls.implicitHeight >= empty.height)
        controls.sources = null
        verify(empty.visible)
        volumeFake.available = true
        volumeFake.percent = NaN
        controls.sources = all
        verify(!findChild(controls, "volume").visible)
    }

    function test_the_sound_of_programs_is_a_row_per_stream() {
        const empty = findChild(sound, "empty")
        verify(empty.visible)
        compare(empty.text, "No program is playing sound")
        const music = createTemporaryObject(streamComponent, runner, { name: "Music", percent: 80 })
        const browser = createTemporaryObject(streamComponent, runner, { name: "Browser", percent: 35 })
        programsFake.streams = [music, browser]
        verify(!empty.visible)
        const rows = findChild(sound, "rows")
        compare(rows.count, 2)
        const first = rows.itemAt(0)
        const second = rows.itemAt(1)
        compare(first.label, "Music")
        compare(first.valueText, "80%")
        compare(first.Accessible.name, "Volume of Music")
        compare(second.value, 0.35)
        tryVerify(() => second.y > first.y)
        compare(sound.implicitHeight, first.height + second.height)
        const track = findChild(second, "track")
        const origin = track.mapToItem(second, 0, 0)
        mouseClick(second, origin.x + track.width * 0.5, origin.y + track.height / 2)
        compare(browser.asked.length, 1)
        fuzzyCompare(browser.asked[0], 50, 1)
        compare(music.asked, [])
        compare(second.value, 0.35)
        browser.percent = 50
        compare(rows.itemAt(1), second, "the same row")
        compare(second.value, 0.5)
        programsFake.available = false
        verify(empty.visible)
        compare(rows.count, 0)
    }

    function test_the_shell_registers_both_in_the_end_island() {
        compare(sections.order, ["controls", "volume", "music", "timer", "agents", "system", "notifications", "alert", "toasts"])
        compare(sections.entries.notifications.home, "notifications")
        compare(sections.entries.alert.home, "center")
        verify(sections.entries.alert.hidden, "the shell opens it itself")
        compare(sections.entries.toasts.home, "notifications")
        verify(sections.entries.toasts.hidden)
        compare(sections.entries.controls.home, "end")
        compare(sections.entries.volume.home, "end")
        compare(sections.entries.controls.name, "Controls")
        compare(sections.entries.volume.name, "Sound of programs")
        compare(sections.entries.music.home, "center")
        compare(sections.entries.timer.home, "center")
        verify(sections.entries.music.below, "its button stands under the island")
        verify(!sections.entries.timer.below)
        compare(sections.entries.music.name, "Music")
        compare(sections.entries.timer.name, "Timer")
        compare(sections.entries.music.icon, "music")
        compare(sections.entries.timer.icon, "timer")
        compare(sections.firstOf.center, "music")
        compare(sections.entries.controls.icon, "sliders-horizontal")
        compare(sections.entries.volume.icon, "volume-2")
        const page = createTemporaryObject(sections.entries.controls.content, runner)
        compare(page.sources, all)
        I18n.catalog = russian
        I18n.language = "ru"
        compare(sections.entries.controls.name, "Управление")
        compare(sections.entries.volume.name, "Звук программ")
        compare(sections.entries.music.name, "Музыка")
        compare(sections.entries.timer.name, "Таймер")
        compare(sections.order, ["controls", "volume", "music", "timer", "agents", "system", "notifications", "alert", "toasts"])
        compare(sections.entries.notifications.home, "notifications")
        compare(sections.entries.alert.home, "center")
        verify(sections.entries.alert.hidden, "the shell opens it itself")
        compare(sections.entries.toasts.home, "notifications")
        verify(sections.entries.toasts.hidden)
    }
}
