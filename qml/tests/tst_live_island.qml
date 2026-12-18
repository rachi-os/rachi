import QtQuick
import QtTest
import Rachi.Ui

// `LiveIsland` (D-007): the open form of an island of the bar. It grows from the rectangle of the closed island
// to the decided width, in its place; it offers only sections that are registered and whose home it is; one
// motion opens and closes it and can be turned midway; the focus goes in and comes back; nothing moves with
// reduced motion. The registry here is the plain shape the component reads: `order` (ids) and `entries` (id to
// name, icon, home, content).
TestCase {
    id: runner
    name: "live_island"
    when: windowShown
    visible: true
    width: 1920
    height: 700

    ThemeFixture { id: theme }

    Component { id: page; Rectangle { implicitHeight: 120; color: "transparent" } }
    // A placeholder section with a control of its own: a press changes the control and nothing else.
    Component {
        id: switching
        Rectangle {
            id: section
            property bool on: false
            property int made: 0
            implicitHeight: 120
            color: "transparent"
            Component.onCompleted: made = Date.now()
            Rectangle {
                objectName: "toggle"
                width: 60
                height: 30
                color: section.on ? "white" : "gray"
                MouseArea { anchors.fill: parent; onClicked: section.on = !section.on }
            }
        }
    }

    Component { id: tall; Rectangle { implicitHeight: 200; color: "transparent" } }

    QtObject {
        id: seven
        property var order: ["controls", "volume", "music", "notifications", "timer", "system", "agents"]
        property var entries: ({
            controls: { name: "Controls", icon: "sliders-horizontal", home: "end", content: switching },
            volume: { name: "Volume", icon: "volume-2", home: "end", content: page },
            music: { name: "Music", icon: "music", home: "center", content: tall, below: true },
            notifications: { name: "Notifications", icon: "bell", home: "notifications", content: page },
            timer: { name: "Timer", icon: "timer", home: "center", content: page },
            system: { name: "System", icon: "gauge", home: "end", content: page },
            agents: { name: "Agents", icon: "bot", home: "agents", content: page }
        })
    }

    QtObject {
        id: two
        property var order: ["volume", "agents"]
        property var entries: ({
            volume: { name: "Volume", icon: "volume-2", home: "end", content: page },
            agents: { name: "Agents", icon: "bot", home: "agents", content: page }
        })
    }

    QtObject {
        id: shown
        property var order: ["music", "timer", "alert"]
        property var entries: ({
            music: { name: "Music", icon: "music", home: "center", content: page },
            timer: { name: "Timer", icon: "timer", home: "center", content: page },
            alert: { name: "Notification", icon: "bell", home: "center", content: page, hidden: true }
        })
    }

    QtObject {
        id: none
        property var order: []
        property var entries: ({})
    }

    Rtl {
        id: root
        anchors.fill: parent

        Item {
            id: elsewhere
            objectName: "elsewhere"
            width: 10
            height: 10
            focus: true
        }

        LiveIsland {
            id: island
            anchors.fill: parent
            registry: seven
            accessibleName: "Island"
        }
    }

    function init() {
        theme.load("dark", "none")
        I18n.catalog = ({ "island-sections": "Sections", "island-close": "Close" })
        root.mirrored = false
        runner.width = 1920
        island.registry = seven
        island.home = "center"
        island.sole = false
        island.present = ({ center: true, end: true, agents: true, notifications: true })
        island.lane = LiveIsland.Center
        island.placement = LiveIsland.Top
        island.origin = Qt.rect(900, 8, 120, 32)
        island.shut()
        elsewhere.forceActiveFocus()
    }

    function luminance(color) {
        const channel = value => value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4)
        return 0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
    }

    function over(color, backdrop) {
        return Qt.rgba(color.r * color.a + backdrop.r * (1 - color.a), color.g * color.a + backdrop.g * (1 - color.a),
            color.b * color.a + backdrop.b * (1 - color.a), 1)
    }

    function contrast(text, surface) {
        const first = luminance(text)
        const second = luminance(surface)
        return (Math.max(first, second) + 0.05) / (Math.min(first, second) + 0.05)
    }

    function body() {
        return Qt.rect(island.surface.x, island.surface.y, island.surface.width, island.surface.height)
    }

    function test_a_hidden_section_has_no_button_and_hides_the_others_while_shown() {
        island.registry = shown
        verify(island.show("music"))
        tryVerify(() => findChild(island, "button-timer") !== null && findChild(island, "button-timer").visible)
        verify(findChild(island, "button-alert") === null, "no round button of its own")
        verify(island.offers("alert"))
        island.choose("alert")
        compare(island.section, "alert")
        verify(findChild(island, "button-timer") === null, "no round button while it is shown")
        verify(findChild(island, "button-music") === null)
    }

    function test_a_hidden_section_has_no_close_button_and_escape_still_closes_it() {
        island.registry = shown
        verify(island.show("alert"))
        verify(!findChild(island, "close").visible, "its cards have their own close")
        const title = findChild(island, "title")
        compare(title.x + title.width, island.surface.width - Theme.component.island.padding)
        verify(island.surface.activeFocus)
        keyClick(Qt.Key_Escape)
        compare(island.progress, 0)
        verify(island.show("music"))
        verify(findChild(island, "close").visible)
        verify(findChild(island, "close").activeFocus)
        island.choose("alert")
        verify(island.surface.activeFocus, "the focus leaves the close button that went away")
    }

    function test_closed_it_is_the_rectangle_of_the_island_and_draws_nothing() {
        compare(island.progress, 0)
        compare(body(), Qt.rect(900, 8, 120, 32))
        verify(!island.surface.visible)
        verify(!island.moving)
    }

    function test_open_geometry_data() {
        const rows = []
        for (const height of [28, 32, 40])
            for (const width of [1920, 1280, 700, 600, 360])
                for (const edge of ["top", "bottom"])
                    for (const lane of ["start", "center", "end"])
                        for (const rtl of [false, true])
                            rows.push({ tag: [height, width, edge, lane, rtl ? "rtl" : "ltr"].join(" "), bar: height, width: width, edge: edge, lane: lane, rtl: rtl })
        return rows
    }

    // Closed and open at every size of the bar, width of the output, edge, lane and direction.
    function test_open_geometry(data) {
        runner.width = data.width
        root.mirrored = data.rtl
        const top = data.edge === "top"
        const closedWidth = Math.min(120, data.width - 16)
        const visualStart = (data.lane === "start") !== data.rtl
        const closedX = data.lane === "center" ? (data.width - closedWidth) / 2 : visualStart && data.lane !== "center" ? 8 : data.width - 8 - closedWidth
        const closedY = top ? 8 : runner.height - 8 - data.bar
        island.placement = top ? LiveIsland.Top : LiveIsland.Bottom
        island.lane = data.lane === "start" ? LiveIsland.Start : data.lane === "center" ? LiveIsland.Center : LiveIsland.End
        island.origin = Qt.rect(closedX, closedY, closedWidth, data.bar)
        compare(body(), Qt.rect(closedX, closedY, closedWidth, data.bar))
        island.home = data.lane === "center" ? "center" : "agents"
        verify(island.show(data.lane === "center" ? "music" : "agents"))
        compare(island.progress, 1)
        const central = data.lane === "center"
        const wanted = Math.min(central ? 560 : 400, data.width - 16)
        compare(island.surface.width, wanted)
        verify(island.surface.x >= 8 && island.surface.x + island.surface.width <= data.width - 8, "inside the output")
        if (central)
            compare(island.surface.x, (data.width - wanted) / 2)
        else if (wanted < data.width - 16)
            compare(island.surface.x, data.lane === "start" !== data.rtl ? closedX : closedX + closedWidth - wanted)
        // The edge the bar is on stays where it was; the island grows away from it.
        if (top)
            compare(island.surface.y, closedY)
        else
            compare(island.surface.y + island.surface.height, closedY + data.bar)
        verify(island.surface.height > data.bar)
        compare(island.surface.radius, 28)
        island.shut()
        compare(body(), Qt.rect(closedX, closedY, closedWidth, data.bar))
    }

    function offered(home) {
        island.home = home
        return seven.order.filter(id => island.offers(id))
    }

    // Every section has one home; no section is offered by two islands at once, and none by nobody.
    function test_a_section_is_offered_by_one_island_only() {
        const homes = ["center", "end", "agents", "notifications"]
        compare(offered("center"), ["music", "timer"])
        compare(offered("end"), ["controls", "volume", "system"])
        compare(offered("agents"), ["agents"])
        compare(offered("notifications"), ["notifications"])
        for (const id of seven.order)
            compare(homes.filter(home => { island.home = home; return island.offers(id) }).length, 1, id)
        island.home = "agents"
        verify(!island.show("controls"), "not its section")
        compare(island.progress, 0)
    }

    // An island that is not on the bar (quiet, or no room) hands its sections to the centre.
    function test_a_section_of_a_hidden_island_moves_to_the_centre() {
        island.present = ({ center: true, end: true, agents: false })
        compare(offered("center"), ["music", "notifications", "timer", "agents"])
        compare(offered("agents"), [])
        compare(offered("notifications"), [])
        compare(offered("end"), ["controls", "volume", "system"])
        const homes = ["center", "end", "agents", "notifications"]
        for (const id of seven.order)
            compare(homes.filter(home => { island.home = home; return island.offers(id) }).length, 1, id)
        island.home = "center"
        compare(island.placeOf("agents"), "center")
        verify(island.show("agents"))
    }

    function test_an_unregistered_section_and_no_registry_open_nothing() {
        island.registry = two
        verify(!island.show("timer"), "a section nobody registered does not open")
        verify(!island.show(""))
        compare(island.progress, 0)
        island.registry = none
        verify(!island.show("music"))
        island.registry = null
        verify(!island.show("music"))
        verify(!island.surface.visible)
    }

    // Another section of the same island swaps the content and the height; nothing closes or opens again.
    function test_another_section_swaps_the_content_without_closing() {
        theme.load("dark", "full")
        verify(island.show("timer"))
        tryCompare(island, "moving", false, 2000)
        compare(findChild(island, "title").text, "Timer")
        compare(island.surface.height, 44 + 120 + 16)
        let moved = 0
        const move = () => { moved += 1 }
        island.progressChanged.connect(move)
        island.choose("music")
        compare(island.section, "music")
        compare(findChild(island, "title").text, "Music")
        verify(island.opened)
        compare(island.progress, 1)
        compare(moved, 0)
        compare(island.surface.height, 44 + 200 + 16)
        island.choose("controls")
        compare(island.section, "music", "a section of another island is not taken")
        island.progressChanged.disconnect(move)
        island.shut()
        tryCompare(island, "moving", false, 2000)
    }

    // D-007: an open island with several sections has their round buttons in a column at its free side: 44 px,
    // 12 px from the island, 54 px from centre to centre. A press shows that section in place; the island stays.
    function test_round_buttons_lead_to_the_sections_of_this_island() {
        island.lane = LiveIsland.End
        island.home = "end"
        island.origin = Qt.rect(1700, 8, 200, 32)
        verify(island.show("controls"))
        const column = findChild(island, "buttons")
        compare(column.count, 3)
        compare(island.shapes.length, 3, "the island, the column, and the place under the centre, empty here")
        compare(island.shapes[1], column)
        tryCompare(island.shapes[2], "width", 0)
        const first = findChild(island, "button-controls")
        const second = findChild(island, "button-volume")
        const third = findChild(island, "button-system")
        const at = item => item.mapToItem(island, 0, 0)
        compare(first.width, 44)
        compare(first.height, 44)
        compare(first.radius, 22)
        // The column lays its buttons out before the next frame.
        tryCompare(column, "height", 54 + 54 + 44)
        compare(at(first).x, island.surface.x - 12 - 44)
        compare(at(first).y, 8 + 32 + 12, "one gap beyond the far edge of the bar: no island of the bar is covered")
        compare(at(second).y - at(first).y, 54)
        compare(at(third).y - at(second).y, 54)
        compare(column.width, 44)
        compare(column.height, 54 + 54 + 44)
        compare(first.Accessible.role, Accessible.Button)
        compare(first.Accessible.name, "Controls")
        compare(second.Accessible.name, "Volume")
        verify(first.current)
        verify(!second.current)
        verify(first.activeFocusOnTab)
        const made = findChild(island, "toggle")
        mouseClick(second)
        compare(island.section, "volume")
        verify(island.opened)
        compare(island.progress, 1)
        verify(second.current)
        verify(!first.current)
        compare(findChild(island, "title").text, "Volume")
        third.forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(island.section, "system")
        mouseClick(first)
        compare(island.section, "controls")
        // Mirrored, the free side is the other one.
        island.origin = Qt.rect(20, 8, 200, 32)
        root.mirrored = true
        compare(island.surface.x, 20)
        compare(at(first).x, island.surface.x + island.surface.width + 12)
        root.mirrored = false
        island.shut()
        compare(column.count, 3)
        verify(!column.visible)
    }

    // At the bottom edge the column ends one gap above the bar, at a side island and at the centre.
    function test_round_buttons_stand_beyond_the_bar_at_the_bottom_edge() {
        const column = findChild(island, "buttons")
        const bottom = name => findChild(island, "button-" + name).mapToItem(island, 0, 0).y + 44
        island.placement = LiveIsland.Bottom
        island.lane = LiveIsland.End
        island.home = "end"
        island.origin = Qt.rect(1700, 1040, 200, 32)
        verify(island.show("controls"))
        tryCompare(column, "height", 54 + 54 + 44)
        compare(bottom("system"), 1040 - 12)
        compare(bottom("controls"), 1040 - 12 - 54 - 54)
        island.shut()
        island.lane = LiveIsland.Center
        island.home = "center"
        island.origin = Qt.rect(900, 1040, 120, 32)
        verify(island.show("music"))
        tryCompare(column, "height", 44)
        compare(bottom("timer"), 1040 - 12)
        compare(bottom("music"), island.surface.y - 12, "at the bottom edge the place under the island is above it")
    }

    function test_an_island_with_one_section_and_the_centre_have_no_round_buttons() {
        island.registry = two
        island.lane = LiveIsland.End
        island.home = "end"
        island.origin = Qt.rect(1700, 8, 200, 32)
        verify(island.show("volume"))
        const column = findChild(island, "buttons")
        compare(column.count, 1)
        verify(!column.several)
        verify(!column.visible)
        verify(!findChild(island, "button-volume").visible)
        compare(island.shapes.length, 1)
        island.shut()
        island.lane = LiveIsland.Center
        island.home = "center"
        island.present = ({ center: true, agents: true })
        island.origin = Qt.rect(900, 8, 120, 32)
        verify(island.show("volume"), "the end island is not on the bar: its section is in the centre")
        compare(column.count, 1)
        verify(!column.visible)
        compare(island.shapes.length, 1)
    }

    // D-007: the round buttons of the centre lead to what the centre offers at that moment: in a column at
    // its start side the sections of the islands that are not on the bar, in the order of the registry, then
    // its own; and under the island, in its middle, the section that asks for that place (music).
    function test_the_round_buttons_of_the_centre_lead_to_what_it_offers_now() {
        const column = findChild(island, "buttons")
        const under = findChild(island, "under")
        const at = name => findChild(island, "button-" + name).mapToItem(island, 0, 0)
        // A section that is not offered has no button of that name.
        const shown = () => island.order.filter(id => findChild(island, "button-" + id) !== null && findChild(island, "button-" + id).visible)
        verify(island.show("music"))
        compare(column.count, 2, "every island is on the bar: only its own")
        compare(shown(), ["music", "timer"])
        tryCompare(column, "height", 44)
        compare(at("timer").x, island.surface.x - 12 - 44)
        compare(at("timer").y, 8 + 32 + 12)
        compare(at("music").x, island.surface.x + (island.surface.width - 44) / 2, "under the middle of the island")
        compare(at("music").y, island.surface.y + island.surface.height + 12)
        compare(island.shapes.length, 3)
        compare(island.shapes[2], under)
        verify(findChild(island, "button-music").current)
        mouseClick(findChild(island, "button-timer"))
        compare(island.section, "timer")
        tryCompare(island, "moving", false)
        compare(at("music").y, island.surface.y + island.surface.height + 12, "it follows the height of the island")
        island.shut()
        island.present = ({ center: true, agents: true, notifications: true })
        verify(island.show("controls"))
        compare(column.count, 5)
        compare(shown(), ["controls", "volume", "music", "timer", "system"])
        tryCompare(column, "height", 3 * 54 + 44)
        compare(at("controls").y, 8 + 32 + 12)
        compare(at("volume").y - at("controls").y, 54)
        compare(at("system").y - at("volume").y, 54)
        compare(at("timer").y - at("system").y, 54, "its own stand below the others")
        verify(findChild(island, "button-controls").current)
        mouseClick(findChild(island, "button-volume"))
        compare(island.section, "volume")
        verify(island.opened)
        compare(island.progress, 1)
        compare(findChild(island, "title").text, "Volume")
        verify(findChild(island, "button-volume").current)
        mouseClick(findChild(island, "button-music"))
        compare(island.section, "music")
        root.mirrored = true
        compare(at("controls").x, island.surface.x + island.surface.width + 12)
        compare(at("music").x, island.surface.x + (island.surface.width - 44) / 2)
        root.mirrored = false
        // The island comes back to the bar: its sections leave the centre.
        island.present = ({ center: true, end: true, agents: true, notifications: true })
        tryCompare(column, "count", 2)
        compare(shown(), ["music", "timer"])
    }

    // D-007, the setting "one central island": the island is the only one of the bar (`sole`), so it offers
    // every section. Its own stay at its start side and under it; the sections that have a home elsewhere
    // stand in a column at its end side, in the order of the registry.
    function test_alone_on_the_bar_the_centre_has_the_other_sections_at_its_end_side() {
        const column = findChild(island, "buttons")
        const beside = findChild(island, "beside")
        const under = findChild(island, "under")
        const at = name => findChild(island, "button-" + name).mapToItem(island, 0, 0)
        const shown = () => island.order.filter(id => findChild(island, "button-" + id) !== null && findChild(island, "button-" + id).visible)
        island.sole = true
        island.present = ({ center: true })
        verify(island.show("music"))
        compare(shown(), ["controls", "volume", "music", "notifications", "timer", "system", "agents"], "none is out of reach")
        compare(column.count, 7)
        tryCompare(beside, "height", 4 * 54 + 44)
        compare(at("timer").x, island.surface.x - 12 - 44, "its own at the start side")
        compare(at("timer").y, 8 + 32 + 12)
        compare(at("controls").x, island.surface.x + island.surface.width + 12, "the others at the end side")
        compare(at("controls").y, 8 + 32 + 12)
        compare(at("volume").y - at("controls").y, 54)
        compare(at("notifications").y - at("volume").y, 54)
        compare(at("system").y - at("notifications").y, 54)
        compare(at("agents").y - at("system").y, 54)
        compare(at("agents").x, at("controls").x)
        compare(at("music").x, island.surface.x + (island.surface.width - 44) / 2, "music stays under the middle")
        compare(island.shapes.length, 4, "the second column takes input too")
        compare(island.shapes[1], column)
        compare(island.shapes[2], under)
        compare(island.shapes[3], beside)
        mouseClick(findChild(island, "button-system"))
        compare(island.section, "system")
        verify(island.opened)
        verify(findChild(island, "button-system").current)
        mouseClick(findChild(island, "button-timer"))
        compare(island.section, "timer")
        root.mirrored = true
        compare(at("controls").x, island.surface.x - 12 - 44, "mirrored, the sides swap")
        compare(at("timer").x, island.surface.x + island.surface.width + 12)
        root.mirrored = false
        island.shut()
        // Not alone: everything is as before, in one column.
        island.sole = false
        island.present = ({ center: true, agents: true, notifications: true })
        verify(island.show("controls"))
        compare(shown(), ["controls", "volume", "music", "timer", "system"])
        compare(at("controls").x, island.surface.x - 12 - 44)
        compare(island.shapes.length, 3)
        verify(!beside.visible)
    }

    function test_the_edge_of_a_round_button_holds_contrast() {
        verify(contrast(over(Theme.color.island.lineStrong, Theme.color.island.bg), Theme.color.island.bg) >= 3)
        verify(contrast(Theme.color.island.secondary, Theme.color.island.bg) >= 4.5)
    }

    function test_the_focus_goes_in_and_comes_back() {
        verify(elsewhere.activeFocus)
        verify(island.show("music"))
        verify(!elsewhere.activeFocus)
        verify(findChild(island, "close").activeFocus)
        keyClick(Qt.Key_Escape)
        compare(island.progress, 0)
        verify(elsewhere.activeFocus)
    }

    function test_names_and_roles() {
        verify(island.show("timer"))
        compare(island.surface.Accessible.role, Accessible.Dialog)
        compare(island.surface.Accessible.name, "Timer")
        const close = findChild(island, "close")
        compare(close.Accessible.role, Accessible.Button)
        compare(close.Accessible.name, "Close")
        verify(close.activeFocusOnTab)
    }

    function test_right_to_left_mirrors_the_header() {
        verify(island.show("music"))
        const close = findChild(island, "close")
        verify(close.mapToItem(island, 0, 0).x > island.surface.x + 280)
        island.shut()
        root.mirrored = true
        verify(island.show("music"))
        verify(close.mapToItem(island, 0, 0).x < island.surface.x + 280)
        compare(island.surface.x, 680)
    }

    function test_escape_the_button_and_a_click_outside_close() {
        let closed = 0
        const count = () => { closed += 1 }
        island.closed.connect(count)
        verify(island.show("music"))
        keyClick(Qt.Key_Escape)
        compare(island.progress, 0)
        verify(island.show("music"))
        mouseClick(findChild(island, "close"))
        compare(island.progress, 0)
        verify(island.show("music"))
        mouseClick(island, 100, 600)
        compare(island.progress, 0)
        compare(closed, 3)
        island.closed.disconnect(count)
    }

    function test_text_holds_contrast_on_the_island_data() {
        const rows = []
        for (const scheme of ["dark", "light"])
            for (const effects of ["full", "reduced", "none"])
                rows.push({ tag: scheme + " " + effects, scheme: scheme, effects: effects })
        return rows
    }

    // The colours are read from the drawn items, and the surface is the most the wallpaper can show through.
    function test_text_holds_contrast_on_the_island(data) {
        theme.load(data.scheme, data.effects)
        Theme.ui.motion = "none"
        verify(island.show("music"))
        compare(island.progress, 1)
        compare(island.surfaceTop, Theme.color.island.bg)
        compare(island.surfaceEnd.a < 1, data.effects === "full")
        const texts = [findChild(island, "title").color, findChild(island, "close").ink, Theme.color.island.muted,
            Theme.color.island.secondary, Theme.color.island.accent, Theme.color.island.danger]
        // On the raised fill of a tile or a card only the two strong roles are drawn: `muted` does not hold
        // there over a white wallpaper (3.4:1), so a section keeps it on the bare surface.
        const raisedTexts = [Theme.color.island.primary, Theme.color.island.secondary]
        for (const backdrop of [Qt.rgba(1, 1, 1, 1), Qt.rgba(0, 0, 0, 1)]) {
            const clearest = over(island.surfaceEnd, backdrop)
            const raised = over(Theme.color.island.hover, clearest)
            for (const text of texts)
                verify(contrast(text, clearest) >= 4.5, text + " on " + clearest + ": " + contrast(text, clearest))
            for (const text of raisedTexts)
                verify(contrast(text, raised) >= 4.5, text + " on a raised tile " + raised + ": " + contrast(text, raised))
        }
        Theme.ui.motion = "normal"
    }

    function test_no_motion_with_reduced_motion_or_without_effects_data() {
        return [
            { tag: "motion reduced", effects: "full", motion: "reduced" },
            { tag: "motion none", effects: "full", motion: "none" },
            { tag: "effects none", effects: "none", motion: "normal" }
        ]
    }

    function test_no_motion_with_reduced_motion_or_without_effects(data) {
        theme.load("dark", data.effects)
        Theme.ui.motion = data.motion
        verify(island.show("music"))
        compare(island.progress, 1)
        verify(!island.moving)
        verify(!island.blurred)
        island.shut()
        compare(island.progress, 0)
        verify(!island.moving)
        Theme.ui.motion = "normal"
    }

    function test_the_blur_is_only_at_full_effects_and_only_while_it_moves() {
        theme.load("dark", "reduced")
        verify(island.show("music"))
        verify(island.moving)
        verify(!island.blurred)
        tryCompare(island, "moving", false, 2000)
        island.shut()
        tryCompare(island, "moving", false, 2000)
        theme.load("dark", "full")
        verify(island.show("music"))
        verify(island.blurred)
        tryCompare(island, "moving", false, 2000)
        verify(!island.blurred)
        compare(island.progress, 1)
        island.shut()
        tryCompare(island, "moving", false, 2000)
    }

    function test_it_opens_in_about_420_ms_and_goes_a_little_past() {
        theme.load("dark", "reduced")
        let highest = 0
        const watch = () => { highest = Math.max(highest, island.progress) }
        island.progressChanged.connect(watch)
        const started = Date.now()
        verify(island.show("music"))
        tryCompare(island, "moving", false, 2000)
        const took = Date.now() - started
        island.progressChanged.disconnect(watch)
        verify(took >= 380 && took < 900, "took " + took)
        compare(island.progress, 1)
        verify(highest > 1 && highest < 1.1, "the overshoot was " + highest)
        compare(island.surface.width, 560)
    }

    // Turned midway, it goes on from where it is: no jump to an end first.
    function test_closing_and_reopening_midway_continues_from_where_it_is() {
        theme.load("dark", "reduced")
        let closed = 0
        const count = () => { closed += 1 }
        island.closed.connect(count)
        verify(island.show("music"))
        tryVerify(() => island.progress > 0.3, 2000)
        const reached = island.progress
        verify(reached < 1)
        island.shut()
        verify(island.moving)
        verify(Math.abs(island.progress - reached) < 0.05, "closing started at " + island.progress + ", it was at " + reached)
        tryVerify(() => island.progress < reached - 0.1, 2000)
        const fallen = island.progress
        verify(fallen > 0)
        verify(island.show("music"))
        verify(Math.abs(island.progress - fallen) < 0.05, "reopening started at " + island.progress + ", it was at " + fallen)
        compare(closed, 0)
        tryCompare(island, "moving", false, 2000)
        compare(island.progress, 1)
        island.shut()
        tryCompare(island, "moving", false, 2000)
        compare(island.progress, 0)
        compare(closed, 1)
        island.closed.disconnect(count)
    }

    // A press on a control inside an open section changes that control only: the same content item stays,
    // the island stays open, and the opening motion does not run again.
    function test_a_press_inside_a_section_changes_only_that_control() {
        theme.load("dark", "full")
        island.lane = LiveIsland.End
        island.home = "end"
        verify(island.show("controls"))
        tryCompare(island, "moving", false, 2000)
        const content = findChild(island, "toggle").parent
        const height = island.surface.height
        let moved = 0
        let closed = 0
        const move = () => { moved += 1 }
        const close = () => { closed += 1 }
        island.progressChanged.connect(move)
        island.movingChanged.connect(move)
        island.closed.connect(close)
        mouseClick(findChild(island, "toggle"))
        verify(content.on)
        mouseClick(findChild(island, "toggle"))
        mouseClick(findChild(island, "toggle"))
        wait(100)
        verify(content.on)
        compare(findChild(island, "toggle").parent, content, "the same item, not a new one")
        verify(island.opened)
        compare(island.progress, 1)
        compare(moved, 0, "no motion ran")
        compare(closed, 0)
        compare(island.surface.height, height)
        verify(!island.blurred)
        island.progressChanged.disconnect(move)
        island.movingChanged.disconnect(move)
        island.closed.disconnect(close)
        island.shut()
        tryCompare(island, "moving", false, 2000)
    }

    function test_at_rest_nothing_runs() {
        theme.load("dark", "full")
        verify(!island.moving)
        verify(!island.surface.visible)
        verify(!island.blurred)
        verify(island.show("music"))
        tryCompare(island, "moving", false, 2000)
        verify(!island.blurred)
        island.shut()
        tryCompare(island, "moving", false, 2000)
        verify(!island.surface.visible)
    }
}
