import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// The bar of the shell (05.10, D-006) over fake sources: every module shows what its source says, has no
// width when the source is absent, says it is not available or gives nonsense, and never takes the bar or
// another module with it. The sources here are plain objects; the real ones are `Rachi.Shell.Sources`.
TestCase {
    id: runner
    name: "shell_bar"
    when: windowShown
    visible: true
    width: 1600
    height: 120

    ThemeFixture { id: theme }

    // The catalogs the shell ships (apps/rachi-shell/i18n), read as `rachi i18n show` gives them: these texts
    // have no variants, so a message is the line after its id.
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
        verify(Object.keys(english).length > 20)
        compare(Object.keys(russian), Object.keys(english))
    }

    component Desktop: QtObject {
        property bool available: true
        property var workspaces: [
            { id: 11, name: null, output: "A", index: 1, active: false, windows: [1] },
            { id: 12, name: null, output: "A", index: 2, active: true, windows: [] },
            { id: 21, name: null, output: "B", index: 1, active: true, windows: [] },
            { id: 13, name: "mail", output: "A", index: 3, active: false, windows: [] }
        ]
        property var focused: []
        function focus(id) { focused.push(id) }
    }
    component Clock: QtObject { property bool available: true; property date now: new Date(2026, 11, 16, 14, 32, 0) }
    component Layout: QtObject { property bool available: true; property string name: "ru"; property string short: "RU" }
    component Battery: QtObject { property bool available: true; property real percent: 82; property bool charging: false }
    component Network: QtObject { property bool available: true; property string kind: "wifi"; property string name: "home" }
    component Volume: QtObject { property bool available: true; property real percent: 45; property bool muted: false }
    component Microphone: QtObject { property bool available: true; property bool active: true }
    component Media: QtObject { property bool available: true; property bool playing: true; property string title: "Says"; property string artist: "Nils Frahm"; property string art: "" }
    component Agents: QtObject { property bool available: true; property string name: "Claude"; property real percent: 13; property real resetsAt: new Date(2026, 11, 20, 3, 32, 0).getTime() }

    component Sources: QtObject {
        property var desktop: Desktop {}
        property var clock: Clock {}
        property var layout: Layout {}
        property var battery: Battery {}
        property var network: Network {}
        property var volume: Volume {}
        property var microphone: Microphone {}
        property var media: Media {}
        property var agents: Agents {}
        property var timer: ShellBar.Countdown { ticking: false }
    }

    Component { id: sourcesComponent; Sources {} }
    Component { id: clockComponent; ShellBar.Clock {} }
    Component {
        id: muteDesktop
        QtObject {
            property bool available: true
            property var workspaces: [{ id: 1, name: null, output: "A", index: 1, active: true, windows: [] }]
        }
    }
    Component {
        id: barComponent
        ShellBar.ShellBar { width: 1600; output: "A" }
    }

    readonly property var modules: ["workspaces", "agentsUsage", "agentsReset", "media", "clock", "date", "bars", "microphone", "layout", "network", "volume", "battery"]
    // What each module reads. The time left of an agent limit is counted from the clock, so it needs both.
    readonly property var sourcesOf: ({ workspaces: ["desktop"], agentsUsage: ["agents"], agentsReset: ["agents", "clock"], clock: ["clock"], date: ["clock"], media: ["media"], bars: ["media"], microphone: ["microphone"], layout: ["layout"], network: ["network"], volume: ["volume"], battery: ["battery"] })

    function init() {
        theme.load("dark", "none")
        I18n.plurals = ({})
        I18n.catalog = english
        I18n.language = "en"
    }

    function make(properties) {
        const sources = createTemporaryObject(sourcesComponent, runner)
        const bar = createTemporaryObject(barComponent, runner, Object.assign({ sources: sources }, properties || {}))
        verify(bar !== null)
        wait(0)
        return bar
    }

    function module(bar, name) {
        const found = findChild(bar, name)
        verify(found !== null, "module " + name)
        return found
    }

    // The squares of the workspaces module that belong to its output, in order.
    function cells(workspaces) {
        const found = []
        for (let index = 0; index < workspaces.squares.count; index++)
            if (workspaces.squares.itemAt(index).mine)
                found.push(workspaces.squares.itemAt(index))
        return found
    }

    function widths(bar) {
        return modules.map(name => module(bar, name).width > 0)
    }

    function test_the_clock_source_ticks_at_the_minute() {
        const clock = createTemporaryObject(clockComponent, runner)
        compare(clock.untilNextMinute(new Date(2026, 11, 16, 14, 32, 0, 0).getTime()), 60000)
        compare(clock.untilNextMinute(new Date(2026, 11, 16, 14, 32, 59, 999).getTime()), 1)
        compare(clock.untilNextMinute(new Date(2026, 11, 16, 23, 59, 30, 0).getTime()), 30000)
        verify(clock.available)
        verify(Math.abs(clock.now.getTime() - Date.now()) < 2000)
        verify(clock.timer.running)
        verify(!clock.timer.repeat)
        const expected = clock.untilNextMinute(clock.now.getTime())
        compare(clock.timer.interval, expected)
        verify(clock.timer.interval > 0 && clock.timer.interval <= 60000)
        // The tick itself: the time is read again and the timer is set to what is left of the new minute.
        clock.now = new Date(2000, 0, 1)
        clock.timer.triggered()
        verify(Math.abs(clock.now.getTime() - Date.now()) < 2000)
        verify(clock.timer.running)
    }

    function test_every_module_shows_what_its_source_says() {
        const bar = make()
        compare(widths(bar), modules.map(() => true))
        compare(module(bar, "clock").label, "14:32")
        compare(module(bar, "date").label, "Wed, 16 Dec")
        compare(module(bar, "layout").label, "RU")
        compare(module(bar, "battery").label, "82%")
        compare(module(bar, "battery").icon, "battery-medium")
        compare(module(bar, "network").icon, "wifi")
        compare(module(bar, "volume").label, "45%")
        compare(module(bar, "volume").icon, "volume-2")
        compare(module(bar, "microphone").icon, "mic")
        compare(module(bar, "media").label, "", "the centre shows the cover, the section has the words")
        compare(module(bar, "agentsUsage").label, "Claude 13%")
        compare(module(bar, "agentsReset").label, "resets in 3 d 13 h")
        compare(bar.height, 40)
        compare(bar.hidden().length, 0)
    }

    function test_every_module_has_an_accessible_name() {
        const bar = make()
        compare(bar.Accessible.name, "Bar, top")
        compare(module(bar, "clock").Accessible.name, "Time: 14:32")
        compare(module(bar, "date").Accessible.name, "Date: Wednesday, 16 December 2026")
        compare(module(bar, "layout").Accessible.name, "Keyboard layout: RU")
        compare(module(bar, "battery").Accessible.name, "Battery: 82 %")
        compare(module(bar, "network").Accessible.name, "Wi-Fi: home")
        compare(module(bar, "volume").Accessible.name, "Volume: 45 %")
        compare(module(bar, "microphone").Accessible.name, "The microphone is in use")
        compare(module(bar, "media").Accessible.name, "Playing: Says")
        compare(module(bar, "agentsUsage").Accessible.name, "Claude: 13 % of the limit used")
        compare(module(bar, "workspaces").Accessible.name, "Workspaces")
        for (const name of modules)
            verify(module(bar, name).Accessible.name.length > 0, name)
    }

    // Absent (no source object), unavailable (the source says so) and failing (the source gives nonsense).
    function test_a_module_without_its_source_has_no_width_and_the_others_stay_data() {
        return [
            { tag: "absent", breakIt: (sources, name) => { sources[name] = null } },
            { tag: "undefined", breakIt: (sources, name) => { sources[name] = undefined } },
            { tag: "unavailable", breakIt: (sources, name) => { sources[name].available = false } },
            { tag: "not an object", breakIt: (sources, name) => { sources[name] = "broken" } }
        ]
    }

    function test_a_module_without_its_source_has_no_width_and_the_others_stay(data) {
        for (const broken of ["desktop", "clock", "layout", "battery", "network", "volume", "microphone", "media", "agents"]) {
            const bar = make()
            data.breakIt(bar.sources, broken)
            wait(0)
            compare(widths(bar), modules.map(name => sourcesOf[name].indexOf(broken) < 0), broken)
            compare(bar.height, 40, broken)
            verify(bar.visible, broken)
        }
    }

    function test_nonsense_from_a_source_hides_its_module_only() {
        const bar = make()
        bar.sources.battery.percent = NaN
        bar.sources.volume.percent = Infinity
        bar.sources.layout.short = ""
        bar.sources.network.kind = "carrier pigeon"
        bar.sources.clock.now = new Date(NaN)
        bar.sources.agents.percent = NaN
        bar.sources.desktop.workspaces = "none"
        bar.sources.media.title = ""
        wait(0)
        compare(widths(bar), modules.map(name => name === "microphone"))
        compare(bar.height, 40)
    }

    function test_no_sources_at_all_is_an_empty_bar_of_the_same_height() {
        const bar = createTemporaryObject(barComponent, runner)
        wait(0)
        compare(widths(bar), modules.map(() => false))
        compare(bar.height, 40)
        compare(bar.Accessible.name, "Bar, top")
    }

    // The modules name roles; the bar holds the colours, so another look is given in one place.
    function test_the_colours_of_the_modules_are_the_roles_the_bar_gives() {
        const bar = make({ preset: "floating" })
        compare(module(bar, "clock").ink, Theme.color.fg.primary)
        compare(module(bar, "date").ink, Theme.color.fg.muted)
        compare(module(bar, "microphone").ink, Theme.color.status.danger.fg)
        compare(cells(module(bar, "workspaces"))[1].children[0].color, Theme.color.accent.fg)
        compare(cells(module(bar, "workspaces"))[1].radius, Theme.radius.s)
        bar.inks.primary = "#123456"
        bar.inks.muted = "#234567"
        bar.inks.secondary = "#345678"
        bar.inks.danger = "#456789"
        bar.inks.accent = "#56789a"
        bar.inks.selected = "#6789ab"
        bar.inks.selectedText = "#56789a"
        compare(module(bar, "clock").ink, "#123456")
        compare(module(bar, "date").ink, "#234567")
        compare(module(bar, "media").ink, "#234567")
        compare(module(bar, "agentsReset").ink, "#234567")
        for (const name of ["layout", "network", "volume", "battery", "agentsUsage"])
            compare(module(bar, name).ink, "#345678", name)
        compare(module(bar, "microphone").ink, "#456789")
        const squares = cells(module(bar, "workspaces"))
        compare(squares[1].color, "#6789ab")
        compare(squares[1].children[0].color, "#56789a")
        compare(squares[0].children[0].color, "#345678")
        compare(bar.shownNames, modules.join(" ") + " ")
    }

    // D-007: on the black islands every module draws with the roles of the island, the same in both schemes;
    // the workspace in use is a light circle with dark text. `fixed` and `floating` keep the roles of the theme.
    function test_on_islands_the_modules_take_the_roles_of_the_island_data() {
        return [{ tag: "dark", scheme: "dark" }, { tag: "light", scheme: "light" }]
    }

    function test_on_islands_the_modules_take_the_roles_of_the_island(data) {
        theme.load(data.scheme, "none")
        const bar = make()
        compare(bar.islandLook(BarPanel.Center, 0).color, Theme.color.island.bg)
        compare(module(bar, "clock").ink, Theme.color.island.primary)
        compare(module(bar, "date").ink, Theme.color.island.muted)
        compare(module(bar, "volume").ink, Theme.color.island.secondary)
        compare(module(bar, "microphone").ink, Theme.color.island.danger)
        const squares = cells(module(bar, "workspaces"))
        compare(squares[1].color, Theme.color.island.selected)
        compare(squares[1].children[0].color, Theme.color.island.selectedText)
        compare(squares[0].children[0].color, Theme.color.island.secondary)
        verify(squares[1].radius >= squares[1].height / 2, "a circle")
        const band = make({ preset: "fixed" })
        compare(module(band, "clock").ink, Theme.color.fg.primary)
        compare(cells(module(band, "workspaces"))[1].color, Theme.color.state.selected)
        theme.load("dark", "none")
    }

    // D-007: the resting face of the centre: the cover before the time and the bars after it while music
    // plays; a timer puts what is left in the place of the bars. A press opens the section of what goes on.
    function test_the_centre_shows_what_plays_and_what_is_left() {
        const bar = make()
        const lead = name => module(bar, name).mapToItem(bar, 0, 0).x
        const centre = bar.centerItems[0]
        const islandOf = name => module(bar, name).parent.island
        verify(module(bar, "media").width > 0)
        verify(module(bar, "bars").width > 0)
        verify(islandOf("clock") !== null)
        compare(islandOf("media"), islandOf("clock"), "no island of its own")
        compare(islandOf("bars"), islandOf("clock"))
        verify(lead("media") < lead("clock"))
        verify(lead("bars") > lead("date"))
        verify(module(bar, "bars").moving !== undefined)
        compare(module(bar, "media").Accessible.name, "Playing: Says")
        compare(module(bar, "bars").ink, bar.inks.accent)
        compare(centre.section, "music")
        bar.sources.timer.setMinutes(10)
        bar.sources.timer.start(0)
        bar.sources.timer.at(19000)
        wait(0)
        compare(module(bar, "timer").label, "9:41")
        compare(module(bar, "timer").ink, bar.inks.accent)
        compare(module(bar, "timer").Accessible.name, "Timer, 9:41 left")
        compare(module(bar, "bars").width, 0, "the time left stands where the bars were")
        verify(module(bar, "media").width > 0)
        compare(centre.section, "music")
        bar.sources.media.playing = false
        wait(0)
        compare(module(bar, "media").width, 0)
        compare(centre.section, "timer", "only the timer goes on")
        bar.sources.timer.at(600000)
        compare(module(bar, "timer").label, "0:00")
        compare(module(bar, "timer").Accessible.name, "Timer, time is up")
        compare(bar.events.current.kind, "timer", "the end of the timer is an event of the island")
        bar.events.done()
        bar.sources.timer.stop()
        bar.sources.timer.choose("stopwatch")
        bar.sources.timer.start(0)
        bar.sources.timer.at(5000)
        compare(module(bar, "timer").Accessible.name, "Stopwatch, 0:05")
        bar.sources.timer.stop()
        wait(0)
        compare(module(bar, "timer").width, 0)
        compare(centre.section, "music")
        bar.sources.media.playing = true
        wait(0)
        theme.load("dark", "full")
        Theme.ui.motion = "normal"
        verify(module(bar, "bars").moving)
        Theme.ui.motion = "none"
        verify(!module(bar, "bars").moving)
        bar.sources.media.playing = false
        Theme.ui.motion = "normal"
        verify(!module(bar, "bars").moving, "nothing plays: nothing moves")
        theme.load("dark", "none")
    }

    // An event takes the resting face of the central island for a while and gives it back (D-007).
    function test_an_event_takes_the_face_of_the_centre_and_returns_it() {
        const bar = make()
        const centre = bar.centerItems[0]
        const event = module(bar, "event")
        bar.events.ticking = false
        tryVerify(() => bar.events.settled)
        compare(event.width, 0, "no event: the face is the usual one")
        verify(bar.shownNames.indexOf("clock ") >= 0)
        bar.sources.volume.percent = 60
        verify(event.width > 0, "a change of volume is shown")
        compare(event.parent.island, module(bar, "clock").parent.island, "in the central island")
        compare(module(bar, "clock").width, 0, "in place of the face")
        compare(module(bar, "media").width, 0)
        compare(module(bar, "bars").width, 0)
        verify(module(bar, "volume").width > 0, "the other islands are what they were")
        compare(event.Accessible.name, "Volume: 60 %")
        compare(centre.section, "music", "a level opens what the island opens")
        bar.events.done()
        compare(event.width, 0)
        verify(module(bar, "clock").width > 0, "the face is back")
        verify(module(bar, "media").width > 0)

        bar.sources.timer.setMinutes(1)
        bar.sources.timer.start(0)
        bar.sources.timer.at(60000)
        compare(bar.events.current.kind, "timer")
        compare(findChild(event, "title").text, "Timer")
        compare(findChild(event, "detail").text, "time is up")
        compare(centre.section, "timer", "a press on the event opens its section")

        // An open island is not interrupted: the event goes, a level is not kept, another waits.
        bar.islandOpen = true
        compare(event.width, 0)
        bar.sources.volume.percent = 70
        bar.sources.battery.charging = true
        compare(event.width, 0)
        bar.islandOpen = false
        compare(bar.events.current.kind, "charging")
        compare(findChild(event, "detail").text, "charging, 82%")
        bar.events.done()
        compare(event.width, 0)
    }

    function test_only_the_islands_show_events_data() {
        return [{ tag: "fixed", preset: "fixed" }, { tag: "floating", preset: "floating" }]
    }

    // ADR-0067 p. 3: the fixed and the floating bar keep the indicator of their own.
    function test_only_the_islands_show_events(data) {
        const bar = make({ preset: data.preset })
        bar.events.ticking = false
        tryVerify(() => bar.events.settled)
        bar.sources.volume.percent = 60
        compare(module(bar, "event").width, 0)
        verify(module(bar, "clock").width > 0)
    }

    function test_quiet_modules_appear_only_with_something_to_show() {
        const bar = make()
        bar.sources.microphone.active = false
        bar.sources.media.playing = false
        wait(0)
        compare(module(bar, "microphone").width, 0)
        compare(module(bar, "media").width, 0)
        compare(module(bar, "bars").width, 0)
        compare(module(bar, "timer").width, 0)
        verify(module(bar, "volume").width > 0)
        bar.sources.microphone.active = true
        wait(0)
        verify(module(bar, "microphone").width > 0)
    }

    function test_states_choose_the_icon() {
        const bar = make()
        bar.sources.battery.charging = true
        bar.sources.volume.muted = true
        bar.sources.network.kind = "wired"
        compare(module(bar, "battery").icon, "battery-charging")
        compare(module(bar, "battery").Accessible.name, "Battery: 82 %, charging")
        compare(module(bar, "volume").icon, "volume-x")
        compare(module(bar, "volume").Accessible.name, "Sound is muted")
        compare(module(bar, "network").icon, "ethernet-port")
        bar.sources.battery.charging = false
        bar.sources.battery.percent = 9
        bar.sources.network.kind = "none"
        compare(module(bar, "battery").icon, "battery-low")
        compare(module(bar, "network").icon, "wifi-off")
        compare(module(bar, "network").Accessible.name, "No network")
        bar.sources.battery.percent = 100
        compare(module(bar, "battery").icon, "battery-full")
        for (const name of ["battery-charging", "battery-low", "battery-full", "battery-medium", "volume-x", "volume-2", "ethernet-port", "wifi-off", "wifi", "mic", "pause", "bot"])
            verify(IconSet.documents[name] !== undefined, name)
    }

    function test_workspaces_of_this_output_are_numbered_and_a_click_asks_for_the_focus() {
        const bar = make()
        const workspaces = module(bar, "workspaces")
        compare(cells(workspaces).map(cell => cell.label), ["1", "2", "mail"])
        compare(cells(workspaces).map(cell => cell.current), [false, true, false])
        compare(cells(workspaces)[1].Accessible.name, "Workspace 2, current")
        compare(cells(workspaces)[0].Accessible.name, "Workspace 1")
        mouseClick(cells(workspaces)[2])
        compare(bar.sources.desktop.focused, [13])
        mouseClick(cells(workspaces)[0])
        compare(bar.sources.desktop.focused, [13, 11])
        bar.output = "B"
        wait(0)
        compare(cells(workspaces).map(cell => cell.label), ["1"])
        bar.sources.desktop.workspaces = [{ id: 5, name: null, output: "B", index: 1, active: true, windows: [] }, { id: 6, name: null, output: "B", index: 2, active: false, windows: [] }]
        wait(0)
        compare(cells(workspaces).map(cell => cell.label), ["1", "2"])
    }

    // M9 T85: the number of a workspace is its place on the output as the compositor counts it (`index` of
    // the `wm` contract), not what the bar would count: the ids and the length of the list say nothing of it.
    function test_a_workspace_is_numbered_by_the_place_the_compositor_gives() {
        const bar = make()
        const workspaces = module(bar, "workspaces")
        bar.sources.desktop.workspaces = [{ id: 9, name: null, output: "A", index: 3, active: false, windows: [] },
            { id: 4, name: null, output: "A", index: 5, active: true, windows: [] }]
        wait(0)
        compare(cells(workspaces).map(cell => cell.label), ["3", "5"])
        compare(cells(workspaces)[1].Accessible.name, "Workspace 5, current")
        // A record without its place is not a workspace the bar can name: it is not drawn, the others are.
        bar.sources.desktop.workspaces = [{ id: 9, name: null, output: "A", active: false, windows: [] },
            { id: 4, name: null, output: "A", index: 2, active: true, windows: [] }]
        wait(0)
        compare(cells(workspaces).map(cell => cell.label), ["2"])
    }

    function test_a_source_that_cannot_focus_does_not_break_a_click() {
        const bar = make()
        bar.sources.desktop = createTemporaryObject(muteDesktop, runner)
        wait(0)
        mouseClick(cells(module(bar, "workspaces"))[0])
        verify(module(bar, "workspaces").width > 0)
    }

    function test_the_clock_at_a_minute_and_a_date_boundary_data() {
        return [
            { tag: "en", language: "en", catalog: english, before: ["23:59", "Wed, 16 Dec"], after: ["00:00", "Thu, 17 Dec"], year: ["00:00", "Fri, 1 Jan"],
              spoken: "Date: Thursday, 17 December 2026" },
            { tag: "ru", language: "ru", catalog: russian, before: ["23:59", "ср, 16 дек."], after: ["00:00", "чт, 17 дек."], year: ["00:00", "пт, 1 янв."],
              spoken: "Дата: четверг, 17 декабря 2026" }
        ]
    }

    function test_the_clock_at_a_minute_and_a_date_boundary(data) {
        I18n.catalog = data.catalog
        I18n.language = data.language
        const bar = make()
        bar.sources.clock.now = new Date(2026, 11, 16, 23, 59, 0)
        compare([module(bar, "clock").label, module(bar, "date").label], data.before)
        bar.sources.clock.now = new Date(2026, 11, 17, 0, 0, 0)
        compare([module(bar, "clock").label, module(bar, "date").label], data.after)
        compare(module(bar, "date").Accessible.name, data.spoken)
        bar.sources.clock.now = new Date(2027, 0, 1, 0, 0, 0)
        compare([module(bar, "clock").label, module(bar, "date").label], data.year)
    }

    function test_a_change_of_language_redraws_the_date() {
        const bar = make()
        compare(module(bar, "date").label, "Wed, 16 Dec")
        I18n.catalog = russian
        I18n.language = "ru"
        compare(module(bar, "date").label, "ср, 16 дек.")
        compare(module(bar, "battery").Accessible.name, "Батарея: 82 %")
    }

    // Without texts (no catalog) the shell runs on: a time is still a time, a name is the id of its text.
    function test_without_a_catalog_the_clock_still_shows_a_time() {
        I18n.catalog = ({})
        I18n.language = ""
        const bar = make()
        verify(/\d\d?[:.]\d\d/.test(module(bar, "clock").label), module(bar, "clock").label)
        verify(module(bar, "date").label.length > 0)
        verify(module(bar, "date").label.indexOf("bar-") < 0, module(bar, "date").label)
        compare(module(bar, "microphone").Accessible.name, "bar-microphone-name")
    }

    function test_the_agent_limit_counts_down_with_the_clock() {
        const bar = make()
        compare(module(bar, "agentsReset").label, "resets in 3 d 13 h")
        bar.sources.clock.now = new Date(2026, 11, 20, 1, 2, 0)
        compare(module(bar, "agentsReset").label, "resets in 2 h 30 min")
        bar.sources.clock.now = new Date(2026, 11, 20, 4, 0, 0)
        compare(module(bar, "agentsReset").width, 0)
        verify(module(bar, "agentsUsage").width > 0)
        bar.sources.agents.resetsAt = NaN
        compare(module(bar, "agentsReset").width, 0)
    }

    function test_the_look_follows_the_settings_data() {
        return [
            { tag: "default", set: {}, kind: BarPanel.Islands, size: BarPanel.M, placement: BarPanel.Top, height: 40, name: "Bar, top" },
            { tag: "fixed", set: { preset: "fixed" }, kind: BarPanel.Fixed, size: BarPanel.M, placement: BarPanel.Top, height: 32, name: "Bar, top" },
            { tag: "floating bottom s", set: { preset: "floating", position: "bottom", density: "s" }, kind: BarPanel.Floating, size: BarPanel.S, placement: BarPanel.Bottom, height: 36, name: "Bar, bottom" },
            { tag: "islands l", set: { density: "l" }, kind: BarPanel.Islands, size: BarPanel.L, placement: BarPanel.Top, height: 48, name: "Bar, top" },
            { tag: "a preset that is not built is the simple bar", set: { preset: "blobs", position: "start", density: "xl" }, kind: BarPanel.Fixed, size: BarPanel.M, placement: BarPanel.Top, height: 32, name: "Bar, top" }
        ]
    }

    function test_the_look_follows_the_settings(data) {
        const bar = make(data.set)
        compare(bar.kind, data.kind)
        compare(bar.size, data.size)
        compare(bar.placement, data.placement)
        compare(bar.height, data.height)
        compare(bar.thickness, data.height)
        compare(bar.Accessible.name, data.name)
        compare(module(bar, "clock").textSize, bar.textSize)
    }

    // D-007: one central island is a setting (`islands` "one"). The bar is then one capsule in the middle
    // with nothing at the sides: the workspaces, the face of the centre and the state of the system, parted
    // by two lines, as the mockup draws it. The limits of the agent are not on it: they are in their section.
    function test_one_central_island_holds_the_whole_bar() {
        const bar = make({ islands: "one" })
        wait(50)
        compare(bar.startItems.length, 0, "nothing at the sides")
        compare(bar.endItems.length, 0)
        compare(bar.centerItems.length, 1)
        compare(Object.keys(bar.homes()), ["center"], "the centre is the only home on the bar")
        compare(bar.shownNames.trim(), "workspaces media clock date bars microphone layout network volume battery")
        verify(bar.shownNames.indexOf("agents") < 0, "the limits of the agent are not on the face")
        const island = module(bar, "clock").parent.island
        for (const name of ["workspaces", "media", "clock", "date", "bars", "microphone", "layout", "network", "volume", "battery"])
            compare(module(bar, name).parent.island, island, name + " is in the one island")
        const rect = bar.islandRect(BarPanel.Center, 0)
        verify(Math.abs(rect.x + rect.width / 2 - bar.width / 2) <= 0.5, "in the middle of the bar, on a whole pixel")
        compare(rect.height, 32)
        compare(bar.islandRect(BarPanel.Start, 0), null)
        compare(bar.islandRect(BarPanel.End, 0), null)
        // The order of the mockup: workspaces, a line, the centre, a line, the state.
        const left = name => module(bar, name).mapToItem(bar, 0, 0).x
        const first = findChild(bar, "partStart")
        const second = findChild(bar, "partEnd")
        verify(first.width > 0 && second.width > 0)
        verify(left("workspaces") < left("partStart"))
        verify(left("partStart") < left("media"))
        verify(left("clock") < left("date"))
        verify(left("bars") < left("partEnd"))
        verify(left("partEnd") < left("microphone"))
        verify(left("volume") < left("battery"))
        compare(bar.centerItems[0].home, "center")
        compare(bar.centerItems[0].section, "music", "a press opens what the centre opens")
        compare(bar.centerItems[0].opens, true)
    }

    // The open island lies over the closed one and is about as wide: the face under it is not drawn, or its
    // ends would show beside the round corners of the open island.
    function test_the_face_of_the_one_island_is_not_drawn_under_the_open_island() {
        const bar = make({ islands: "one" })
        wait(50)
        const face = module(bar, "clock").parent.parent
        compare(face.opacity, 1)
        bar.islandOpen = true
        compare(face.opacity, 0)
        compare(bar.shownNames.trim(), "workspaces media clock date bars microphone layout network volume battery", "it keeps its place")
        verify(bar.islandRect(BarPanel.Center, 0).width > 400)
        bar.islandOpen = false
        compare(face.opacity, 1)
        const small = make()
        wait(50)
        small.islandOpen = true
        compare(module(small, "clock").parent.parent.opacity, 1, "small islands keep their faces")
        compare(module(small, "volume").parent.parent.opacity, 1)
    }

    function test_one_central_island_shows_an_event_alone() {
        const bar = make({ islands: "one" })
        const event = module(bar, "event")
        bar.events.ticking = false
        tryVerify(() => bar.events.settled)
        bar.sources.volume.percent = 60
        verify(event.width > 0)
        for (const name of ["workspaces", "partStart", "clock", "date", "media", "bars", "partEnd", "layout", "network", "volume", "battery"])
            compare(module(bar, name).width, 0, name + " gives its place to the event")
        compare(bar.shownNames.trim(), "event")
        bar.events.done()
        compare(event.width, 0)
        verify(module(bar, "workspaces").width > 0, "the face is back")
        verify(module(bar, "battery").width > 0)
        verify(module(bar, "partEnd").width > 0)
    }

    function test_a_part_without_anything_has_no_line() {
        const bar = make({ islands: "one" })
        for (const name of ["microphone", "layout", "network", "volume", "battery"])
            bar.sources[name] = null
        wait(50)
        compare(module(bar, "partEnd").width, 0, "no state: no line before it")
        verify(module(bar, "partStart").width > 0)
        bar.sources.desktop = null
        wait(50)
        compare(module(bar, "partStart").width, 0)
        compare(bar.shownNames.trim(), "media clock date bars")
    }

    function test_the_setting_is_followed_while_the_bar_stands() {
        const bar = make()
        wait(50)
        const small = "workspaces agentsUsage agentsReset media clock date bars microphone layout network volume battery"
        compare(bar.shownNames.trim(), small)
        compare(Object.keys(bar.homes()).sort(), ["agents", "center", "end"])
        bar.islands = "one"
        wait(50)
        compare(Object.keys(bar.homes()), ["center"])
        compare(bar.shownNames.trim(), "workspaces media clock date bars microphone layout network volume battery")
        bar.islands = "small"
        wait(50)
        compare(Object.keys(bar.homes()).sort(), ["agents", "center", "end"])
        compare(bar.shownNames.trim(), small)
        verify(module(bar, "volume").parent.island !== module(bar, "clock").parent.island)
        compare(module(bar, "partStart").width, 0, "small islands have no lines")
    }

    function test_only_the_islands_can_be_one_data() {
        return [{ tag: "fixed", preset: "fixed" }, { tag: "floating", preset: "floating" }, { tag: "unknown", preset: "rail" }]
    }

    function test_only_the_islands_can_be_one(data) {
        const bar = make({ preset: data.preset, islands: "one" })
        wait(50)
        compare(bar.startItems.length, 3, "the lanes stay")
        compare(bar.endItems.length, 1)
        verify(bar.shownNames.indexOf("agentsUsage ") >= 0)
        compare(module(bar, "partStart").width, 0)
    }

    // M9 T85: `rachi bar module` is read. The modules of an island stand in the order of their lane as
    // `rachi bar show` gives it, and a module the lane does not name is not on the bar.
    readonly property var turned: ({ start: ["workspaces", "agentsReset", "agentsUsage"],
        center: ["clock", "media", "date", "timer", "bars"],
        end: ["battery", "volume", "network", "layout", "microphone"] })

    function leftOf(bar, name) {
        return module(bar, name).mapToItem(bar, 0, 0).x
    }

    function test_the_modules_stand_in_the_order_of_their_lane_data() {
        return [{ tag: "islands", set: {} }, { tag: "fixed", set: { preset: "fixed" } }, { tag: "floating", set: { preset: "floating" } }]
    }

    function test_the_modules_stand_in_the_order_of_their_lane(data) {
        const bar = make(Object.assign({ lanes: turned }, data.set))
        wait(50)
        const order = "workspaces agentsReset agentsUsage clock media date bars battery volume network layout microphone"
        compare(bar.shownNames.trim(), order)
        const names = order.split(" ")
        for (let index = 1; index < names.length; index++)
            verify(leftOf(bar, names[index - 1]) < leftOf(bar, names[index]), names[index - 1] + " stands before " + names[index])
        compare(module(bar, "battery").parent.island, module(bar, "microphone").parent.island, "the island keeps its modules")
    }

    function test_without_lanes_the_order_is_the_decided_one() {
        const bar = make()
        wait(50)
        compare(bar.shownNames.trim(), "workspaces agentsUsage agentsReset media clock date bars microphone layout network volume battery")
    }

    function test_a_module_taken_off_the_bar_is_not_drawn_and_its_island_closes_up() {
        const whole = make()
        const bar = make({ lanes: { start: ["workspaces", "agentsUsage"], center: ["media", "clock", "timer", "bars"], end: ["microphone", "network", "volume", "battery"] } })
        wait(50)
        compare(bar.shownNames.trim(), "workspaces agentsUsage media clock bars microphone network volume battery")
        verify(bar.islandRect(BarPanel.End, 0).width < whole.islandRect(BarPanel.End, 0).width, "the end island is narrower without the layout")
        verify(bar.islandRect(BarPanel.Center, 0).width < whole.islandRect(BarPanel.Center, 0).width)
        compare(bar.hidden().length, 0, "a module taken off is not one hidden for lack of room")
    }

    function test_an_island_whose_modules_are_all_taken_off_is_not_drawn() {
        const bar = make({ lanes: { start: ["workspaces"], center: ["clock"], end: [] } })
        wait(50)
        compare(bar.shownNames.trim(), "workspaces clock")
        compare(Object.keys(bar.homes()), ["center"])
    }

    function test_the_one_island_follows_the_lanes_too() {
        const bar = make({ islands: "one", lanes: { start: [], center: ["date", "clock"], end: ["battery", "volume"] } })
        wait(50)
        compare(bar.shownNames.trim(), "date clock battery volume")
        verify(leftOf(bar, "date") < leftOf(bar, "clock"))
        verify(leftOf(bar, "battery") < leftOf(bar, "volume"))
        compare(findChild(bar, "partStart").width, 0, "no line before a part that is not there")
        verify(findChild(bar, "partEnd").width > 0)
    }

    // M9 T85: `bar.background` and `bar.opacity` are drawn by the strip and the floating bar. The islands are
    // black capsules (D-007); without effects every background is opaque (D-005).
    function test_the_background_follows_the_settings_data() {
        return [
            { tag: "floating, as the theme says", set: { preset: "floating" }, effects: "full", alpha: 0.9 },
            { tag: "floating at a half", set: { preset: "floating", backgroundOpacity: 0.5 }, effects: "full", alpha: 0.5 },
            { tag: "fixed at a half", set: { preset: "fixed", backgroundOpacity: 0.5 }, effects: "full", alpha: 0.5 },
            { tag: "opaque", set: { preset: "floating", background: "opaque", backgroundOpacity: 0.5 }, effects: "full", alpha: 1 },
            { tag: "beyond the range", set: { preset: "fixed", backgroundOpacity: 7 }, effects: "full", alpha: 1 },
            { tag: "without effects", set: { preset: "floating", backgroundOpacity: 0.5 }, effects: "none", alpha: 1 }
        ]
    }

    function test_the_background_follows_the_settings(data) {
        theme.load("dark", data.effects)
        const bar = make(data.set)
        fuzzyCompare(bar.bandLook().color.a, data.alpha, 0.004)
    }

    function test_the_islands_stay_black_whatever_the_background_says() {
        theme.load("dark", "full")
        const bar = make({ background: "clear", backgroundOpacity: 0.3 })
        wait(50)
        compare(bar.islandLook(BarPanel.Center, 0).color, Theme.color.island.bg)
    }

    function test_a_narrow_output_keeps_the_height_and_hides_by_priority() {
        const bar = make({ width: 420 })
        wait(50)
        compare(bar.height, 40)
        verify(bar.hidden().length > 0)
        verify(module(bar, "workspaces").parent.visible)
        verify(module(bar, "clock").parent.visible)
        verify(module(bar, "microphone").parent.visible)
        verify(!module(bar, "agentsReset").parent.visible)
    }
}
