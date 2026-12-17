import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// The sections of the central island (D-007): the timer over the shell's own countdown, and music over a
// fake media source of the shape the real one has. The countdown is told the time by the test (`at`), so
// nothing here waits for a second to pass. A press asks the source or the countdown and changes nothing else.
TestCase {
    id: runner
    name: "shell_centre"
    when: windowShown
    visible: true
    width: 560
    height: 600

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
    }

    ShellBar.Countdown {
        id: countdown
        ticking: false
    }

    QtObject {
        id: mediaFake
        property bool available: true
        property bool has: true
        property bool playing: true
        property string title: "Says"
        property string artist: "Nils Frahm"
        property string art: ""
        property real position: 192
        property real length: 498
        property bool shuffle: false
        property bool canShuffle: true
        property bool canNext: true
        property bool canPrevious: true
        property bool canToggle: true
        property bool queue: false
        property int watchers: 0
        property var asked: []
        function toggle() { asked = asked.concat(["toggle"]) }
        function next() { asked = asked.concat(["next"]) }
        function previous() { asked = asked.concat(["previous"]) }
        function setShuffle(on) { asked = asked.concat(["shuffle " + on]) }
    }

    QtObject {
        id: all
        property var media: mediaFake
        property var timer: countdown
    }

    Rtl {
        id: root
        anchors.fill: parent

        ShellBar.TimerSection {
            id: timer
            width: 512
            sources: all
        }
    }

    // Made for each test and gone after it: the section counts itself in and out of its source.
    Component {
        id: musicPage
        ShellBar.MusicSection {}
    }

    property var music: null

    function init() {
        theme.load("dark", "none")
        I18n.plurals = ({})
        I18n.catalog = english
        I18n.language = "en"
        root.mirrored = false
        countdown.stop()
        countdown.choose("timer")
        countdown.setMinutes(15)
        mediaFake.has = true
        mediaFake.playing = true
        mediaFake.art = ""
        mediaFake.position = 192
        mediaFake.length = 498
        mediaFake.shuffle = false
        mediaFake.canShuffle = true
        mediaFake.queue = false
        mediaFake.asked = []
        mediaFake.watchers = 0
        music = createTemporaryObject(musicPage, root, { sources: all, y: 240, width: 512 })
        wait(20)
    }

    function test_the_countdown_counts_down_and_ends_without_a_sound() {
        compare(countdown.text, "15:00")
        verify(!countdown.running)
        countdown.start(1000)
        verify(countdown.running)
        compare(countdown.text, "15:00")
        countdown.at(1000 + 61000)
        compare(countdown.text, "13:59")
        verify(!countdown.ended)
        countdown.at(1000 + 15 * 60000)
        verify(!countdown.running, "the time is up")
        verify(countdown.ended)
        compare(countdown.text, "0:00")
        countdown.stop()
        verify(!countdown.ended)
        compare(countdown.text, "15:00")
    }

    function test_the_minutes_stay_between_one_and_thirty() {
        countdown.setMinutes(0)
        compare(countdown.minutes, 1)
        countdown.setMinutes(45)
        compare(countdown.minutes, 30)
        countdown.setMinutes(7.4)
        compare(countdown.minutes, 7)
        countdown.start(0)
        countdown.setMinutes(20)
        compare(countdown.minutes, 7, "not while it runs")
    }

    function test_pomodoro_is_twenty_five_minutes_and_the_stopwatch_counts_up() {
        countdown.choose("pomodoro")
        compare(countdown.text, "25:00")
        countdown.start(0)
        countdown.at(60000)
        compare(countdown.text, "24:00")
        countdown.choose("stopwatch")
        compare(countdown.mode, "pomodoro", "the mode stays while it runs")
        countdown.stop()
        countdown.choose("stopwatch")
        compare(countdown.text, "0:00")
        countdown.start(5000)
        countdown.at(5000 + 125000)
        compare(countdown.text, "2:05")
        verify(countdown.running)
        countdown.at(5000 + 3 * 3600000)
        verify(countdown.running, "a stopwatch does not end")
        compare(countdown.text, "180:00")
        countdown.choose("no such mode")
        compare(countdown.mode, "stopwatch")
    }

    function test_the_timer_section_sets_starts_and_stops() {
        const start = findChild(timer, "start")
        const ruler = findChild(timer, "ruler")
        const clock = findChild(timer, "clock")
        compare(clock.text, "15:00")
        compare(start.Accessible.role, Accessible.Button)
        compare(start.Accessible.name, "Start")
        compare(ruler.Accessible.role, Accessible.Slider)
        mouseClick(ruler, ruler.width / 3, ruler.height / 2)
        compare(countdown.minutes, 10)
        compare(clock.text, "10:00")
        mouseClick(ruler, 0, ruler.height / 2)
        compare(countdown.minutes, 1, "never less than a minute")
        mouseClick(findChild(timer, "mode-pomodoro"))
        compare(countdown.mode, "pomodoro")
        compare(clock.text, "25:00")
        verify(findChild(timer, "mode-pomodoro").chosen)
        verify(!findChild(timer, "mode-timer").chosen)
        mouseClick(findChild(timer, "mode-stopwatch"))
        verify(!ruler.visible, "a stopwatch has no length to set")
        mouseClick(findChild(timer, "mode-timer"))
        verify(ruler.visible)
        mouseClick(start)
        verify(countdown.running)
        const stop = findChild(timer, "stop")
        verify(stop.visible)
        verify(!start.visible)
        compare(stop.Accessible.name, "Stop")
        compare(findChild(timer, "running").text, countdown.text)
        mouseClick(stop)
        verify(!countdown.running)
        verify(start.visible)
    }

    function test_the_timer_section_says_when_the_time_is_up() {
        countdown.setMinutes(1)
        countdown.start(0)
        countdown.at(60000)
        verify(countdown.ended)
        compare(findChild(timer, "label").text, "Time is up")
        compare(findChild(timer, "running").text, "0:00")
        mouseClick(findChild(timer, "stop"))
        verify(!countdown.ended)
        I18n.catalog = russian
        I18n.language = "ru"
        compare(findChild(timer, "start").Accessible.name, "Старт")
        compare(findChild(timer, "mode-stopwatch").text, "Секундомер")
    }

    function test_the_timer_section_mirrors() {
        const start = findChild(timer, "start")
        const across = item => item.mapToItem(timer, 0, 0).x
        verify(across(start) > timer.width / 2)
        root.mirrored = true
        tryVerify(() => across(start) < timer.width / 2)
    }

    function test_music_shows_the_track_and_asks_the_player() {
        compare(findChild(music, "title").text, "Says")
        compare(findChild(music, "artist").text, "Nils Frahm")
        compare(findChild(music, "position").text, "3:12")
        compare(findChild(music, "length").text, "8:18")
        const track = findChild(music, "track")
        fuzzyCompare(findChild(music, "fill").width / track.width, 192 / 498, 0.01)
        const play = findChild(music, "toggle")
        compare(play.Accessible.name, "Pause")
        compare(play.Accessible.role, Accessible.Button)
        mouseClick(play)
        mouseClick(findChild(music, "next"))
        mouseClick(findChild(music, "previous"))
        mouseClick(findChild(music, "shuffle"))
        compare(mediaFake.asked, ["toggle", "next", "previous", "shuffle true"])
        compare(findChild(music, "title").text, "Says", "nothing else changed")
        mediaFake.playing = false
        compare(play.Accessible.name, "Play")
        compare(findChild(music, "previous").Accessible.name, "Previous")
        compare(findChild(music, "next").Accessible.name, "Next")
    }

    function test_music_leaves_out_what_the_player_does_not_give() {
        verify(findChild(music, "queue") === null || !findChild(music, "queue").visible, "no track list: no queue button")
        mediaFake.canShuffle = false
        verify(!findChild(music, "shuffle").visible)
        mediaFake.length = NaN
        verify(!findChild(music, "progress").visible)
        compare(findChild(music, "cover").source, "", "no picture: the stand-in")
        mediaFake.art = Qt.resolvedUrl("../gallery/fixtures/no-such-cover.png")
        compare(findChild(music, "cover").source, mediaFake.art)
        mediaFake.has = false
        verify(findChild(music, "empty").visible)
        compare(findChild(music, "empty").text, "Nothing is playing")
        verify(!findChild(music, "toggle").visible)
    }

    function test_the_position_is_watched_only_while_the_section_is_there() {
        compare(mediaFake.watchers, 1)
        music.sources = null
        compare(mediaFake.watchers, 0, "another source: counted out of this one")
        music.sources = all
        compare(mediaFake.watchers, 1)
        music.destroy()
        tryCompare(mediaFake, "watchers", 0)
    }

    function test_the_bars_move_only_while_music_plays_and_motion_is_on() {
        const bars = findChild(music, "bars")
        compare(bars.count, 7)
        theme.load("dark", "full")
        Theme.ui.motion = "normal"
        verify(bars.moving)
        mediaFake.playing = false
        verify(!bars.moving)
        mediaFake.playing = true
        Theme.ui.motion = "none"
        verify(!bars.moving, "reduced motion: the bars stand")
        Theme.ui.motion = "normal"
    }
}
