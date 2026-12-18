import QtQuick
import QtTest
import Rachi.Ui
import "../../apps/rachi-shell/Rachi/Shell/Bar" as ShellBar

// One bar per output (05.10): `BarOnOutput` asks `Surfaces.bar` once the host of window surfaces exists,
// with the edge and the thickness of the look, and takes its surface away when the output goes. The host
// here is a fake that does what `SurfaceHost` of the shell does without a compositor.
TestCase {
    id: runner
    name: "shell_bar_outputs"
    when: windowShown
    visible: true
    width: 800
    height: 120

    ThemeFixture { id: theme }

    Component {
        id: surfaceComponent
        Item {
            property var output
            property string edge
            property real reserved
            property Component content
            property Item item: null
            width: 800
            Component.onCompleted: item = content.createObject(this, { width: width })
        }
    }

    Item {
        id: fake
        property var asked: []
        property var live: []
        function bar(output, edge, reserved, content) {
            const surface = surfaceComponent.createObject(fake, { output: output, edge: edge, reserved: reserved, content: content })
            asked.push(output.name + " " + edge + " " + reserved)
            live.push(surface)
            surface.Component.destruction.connect(() => { fake.live = fake.live.filter(other => other !== surface) })
            return surface
        }

        property var islands: []
        property int islandsAsked: 0
        // A real surface has no size until the compositor has answered.
        property bool unsized: false
        function island(output, edge, content) {
            const surface = islandComponent.createObject(fake, { output: output, edge: edge, content: content, unsized: Qt.binding(() => fake.unsized) })
            islandsAsked += 1
            islands.push(surface)
            surface.Component.destruction.connect(() => { fake.islands = fake.islands.filter(other => other !== surface) })
            return surface
        }
    }

    Component {
        id: islandComponent
        Item {
            property var output
            property string edge
            property Component content
            property Item item: null
            property bool unsized: false
            width: unsized ? 0 : 800
            height: unsized ? 0 : 600
            Component.onCompleted: item = content.createObject(this, { width: Qt.binding(() => width), height: Qt.binding(() => height) })
        }
    }

    Component { id: sectionPage; Item { implicitHeight: 100 } }
    Component { id: sectionsComponent; ShellBar.IslandSections {} }

    function sections(ids) {
        const made = createTemporaryObject(sectionsComponent, runner)
        for (const id of ids)
            made.register(id, id, "bot", ({ music: "center", controls: "end", agents: "agents" })[id], sectionPage)
        return made
    }

    function openOn(place) {
        return place.island !== null && place.island.opened ? place.island.section + "@" + place.island.lane : "closed"
    }

    // D-007: one island is open per output; another one closes the first; the output going away closes it; and
    // an island with no section registered for it does not open (the shell registers none yet).
    function test_one_island_is_open_per_output_and_goes_with_it() {
        const registry = sections(["music", "controls", "agents"])
        const first = place({ output: { name: "A" }, sections: registry })
        const second = place({ output: { name: "B" }, sections: registry })
        wait(0)
        compare(fake.islandsAsked, 0, "nothing is asked for at rest")
        verify(first.toggle(BarPanel.Center, 0, "music"))
        compare(fake.islands.length, 1)
        compare(fake.islands[0].output.name, "A")
        compare(fake.islands[0].edge, "top")
        compare(openOn(first), "music@" + LiveIsland.Center)
        const rect = first.surface.item.islandRect(BarPanel.Center, 0)
        compare(first.island.origin, Qt.rect(rect.x, rect.y, rect.width, rect.height))
        verify(second.toggle(BarPanel.Center, 0, "music"))
        compare(fake.islands.length, 2, "each output has its own")
        verify(first.toggle(BarPanel.End, 0, "controls"))
        compare(fake.islands.length, 2, "the same surface carries the next island of that output")
        compare(openOn(first), "controls@" + LiveIsland.End)
        compare(openOn(second), "music@" + LiveIsland.Center)
        compare(fake.asked, ["A top 40", "B top 40"], "opening asks for no other bar: the reserved zone stays")
        verify(first.toggle(BarPanel.End, 0, "controls"), "a second press closes")
        tryVerify(() => fake.islands.length === 1)
        compare(first.island, null)
        second.destroy()
        tryVerify(() => fake.islands.length === 0)
    }

    // The surface of the island has no size when it is made: the island opens once it has one, where the
    // island of the bar is, and a look that changes meanwhile takes the request away.
    function test_an_island_waits_for_the_size_of_its_surface() {
        fake.unsized = true
        const made = place({ output: { name: "A" }, sections: sections(["music"]) })
        wait(0)
        verify(made.toggle(BarPanel.Center, 0, "music"), "the press is taken")
        compare(openOn(made), "closed")
        fake.unsized = false
        compare(openOn(made), "music@" + LiveIsland.Center)
        const rect = made.surface.item.islandRect(BarPanel.Center, 0)
        compare(made.island.origin, Qt.rect(rect.x, rect.y, rect.width, rect.height))
        verify(made.toggle(BarPanel.Center, 0, "music"))
        tryCompare(made, "island", null)
        fake.unsized = true
        verify(made.toggle(BarPanel.Center, 0, "music"))
        made.preset = "fixed"
        tryCompare(made, "island", null)
        fake.unsized = false
        wait(20)
        compare(openOn(made), "closed")
    }

    function test_an_island_without_a_section_does_not_open() {
        const empty = place({ output: { name: "A" }, sections: sections([]) })
        wait(0)
        verify(!empty.toggle(BarPanel.Center, 0, "music"))
        verify(!empty.toggle(BarPanel.Start, 2, "agents"))
        compare(fake.islandsAsked, 0)
        const bare = place({ output: { name: "B" } })
        wait(0)
        verify(!bare.toggle(BarPanel.Center, 0, "music"))
        compare(fake.islandsAsked, 0)
        const some = place({ output: { name: "C" }, sections: sections(["agents"]) })
        wait(0)
        verify(!some.toggle(BarPanel.End, 0, "controls"))
        verify(some.toggle(BarPanel.Start, 2, "agents"))
        compare(fake.islandsAsked, 1)
    }

    QtObject {
        id: onlyTheClock
        property var clock: QtObject { property bool available: true; property date now: new Date(2026, 11, 16, 14, 32, 0) }
    }

    // D-007: while the home island of a section is not on the bar, the centre offers it; an island pressed
    // whose own section is not registered opens the first one that is at home there.
    function test_the_centre_offers_the_sections_of_an_island_that_is_not_on_the_bar() {
        const registry = sections(["controls", "agents"])
        const bare = place({ output: { name: "A" }, sections: registry, sources: onlyTheClock })
        wait(0)
        compare(bare.surface.item.homes(), ({ center: true }))
        bare.surface.item.islandPressed(BarPanel.Center, 0, "music")
        compare(openOn(bare), "controls@" + LiveIsland.Center)
        compare(bare.island.home, "center")
        verify(bare.island.offers("agents"), "and the other one whose island is absent")
        // Its round buttons are those two, and one of them swaps the section in place.
        const column = findChild(bare.island, "buttons")
        compare(column.count, 2)
        verify(column.visible)
        mouseClick(findChild(bare.island, "button-agents"))
        compare(openOn(bare), "agents@" + LiveIsland.Center)
        const full = place({ output: { name: "B" }, sections: sections(["controls"]) })
        wait(0)
        // The island of the agents is text only and has no width where no font is installed: not asked here.
        verify(full.surface.item.homes().center === true)
        verify(full.surface.item.homes().end === true)
        verify(!full.toggle(BarPanel.Center, 0, "music"), "every section is in its own island: the centre has none")
        full.surface.item.islandPressed(BarPanel.End, 0, "sound")
        compare(openOn(full), "controls@" + LiveIsland.End, "the first section at home in the pressed island")
        compare(full.island.home, "end")
    }

    function test_a_press_on_the_bar_opens_and_fixed_never_does() {
        const registry = sections(["music", "controls", "agents"])
        const made = place({ output: { name: "A" }, sections: registry })
        wait(0)
        made.surface.item.islandPressed(BarPanel.Center, 0, "music")
        compare(openOn(made), "music@" + LiveIsland.Center)
        made.surface.item.islandPressed(BarPanel.Center, 0, "music")
        tryCompare(made, "island", null)
        made.preset = "fixed"
        tryVerify(() => made.surface !== null && made.surface.item.preset === "fixed")
        verify(!made.toggle(BarPanel.Center, 0, "music"), "only islands open")
        compare(fake.islands.length, 0)
    }

    // A press on the bar beside the open island closes it; a press on another island that opens leaves that
    // one open instead (the bar says the press first, then the island).
    function test_a_press_on_the_bar_closes_the_open_island() {
        const made = place({ output: { name: "A" }, sections: sections(["music", "controls"]) })
        wait(0)
        verify(made.toggle(BarPanel.Center, 0, "music"))
        made.surface.item.pressed()
        tryCompare(made, "island", null)
        compare(fake.islands.length, 0)
        verify(made.toggle(BarPanel.Center, 0, "music"))
        made.surface.item.pressed()
        made.surface.item.islandPressed(BarPanel.End, 0, "controls")
        compare(openOn(made), "controls@" + LiveIsland.End)
        wait(50)
        compare(openOn(made), "controls@" + LiveIsland.End, "the close of the first does not take the second")
        compare(fake.islands.length, 1)
    }

    function test_a_changed_look_closes_the_open_island() {
        const made = place({ output: { name: "A" }, sections: sections(["music"]) })
        wait(0)
        verify(made.toggle(BarPanel.Center, 0, "music"))
        made.position = "bottom"
        tryVerify(() => fake.islands.length === 0)
        compare(made.island, null)
        tryVerify(() => made.surface !== null && made.surface.edge === "bottom")
        verify(made.toggle(BarPanel.Center, 0, "music"))
        compare(fake.islands[0].edge, "bottom")
        compare(made.island.placement, LiveIsland.Bottom)
        const rect = made.surface.item.islandRect(BarPanel.Center, 0)
        compare(made.island.origin.y + made.island.origin.height, 600 - (40 - rect.y - rect.height))
    }

    QtObject {
        id: fakeSources
        property var clock: QtObject { property bool available: true; property date now: new Date(2026, 11, 16, 14, 32, 0) }
        // Something for the end island and for the island of the agents to show, so that both are on the bar.
        property var volume: QtObject { property bool available: true; property real percent: 45; property bool muted: false }
        property var agents: QtObject { property bool available: true; property string name: "Claude"; property real percent: 13; property real resetsAt: NaN }
        property var desktop: QtObject {
            property bool available: true
            property var workspaces: [{ id: 1, name: null, output: "A", index: 1, active: true, windows: [] }, { id: 2, name: null, output: "B", index: 1, active: true, windows: [] }, { id: 3, name: null, output: "B", index: 2, active: false, windows: [] }]
        }
    }

    Component {
        id: placeComponent
        ShellBar.BarOnOutput {}
    }

    function init() {
        theme.load("dark", "none")
        I18n.catalog = ({})
        fake.asked = []
        fake.islandsAsked = 0
        fake.unsized = false
        Surfaces.host = fake
        Surfaces.windowSurfaces = true
    }

    function cleanup() {
        Surfaces.host = null
        Surfaces.windowSurfaces = false
    }

    function cells(workspaces) {
        const found = []
        for (let index = 0; index < workspaces.squares.count; index++)
            if (workspaces.squares.itemAt(index).mine)
                found.push(workspaces.squares.itemAt(index))
        return found
    }

    function place(properties) {
        return createTemporaryObject(placeComponent, runner, Object.assign({ sources: fakeSources }, properties))
    }

    function names() {
        return fake.live.map(surface => surface.output.name)
    }

    function test_each_output_gets_its_bar_and_loses_it_when_it_goes() {
        const first = place({ output: { name: "A" } })
        const second = place({ output: { name: "B" } })
        compare(fake.asked, ["A top 40", "B top 40"])
        compare(names(), ["A", "B"])
        compare(fake.live[1].item.output, "B")
        wait(0)
        compare(cells(findChild(fake.live[1].item, "workspaces")).length, 2)
        compare(cells(findChild(fake.live[0].item, "workspaces")).length, 1)
        compare(findChild(fake.live[0].item, "clock").label.length > 0, true)
        const third = place({ output: { name: "C" } })
        compare(names(), ["A", "B", "C"])
        second.destroy()
        tryVerify(() => fake.live.length === 2)
        compare(names(), ["A", "C"])
        first.destroy()
        third.destroy()
        tryVerify(() => fake.live.length === 0)
    }

    // The host takes the screen of an unplugged output away before the object that holds its bar.
    function test_a_screen_taken_away_takes_the_bar_without_an_error() {
        failOnWarning(/TypeError/)
        const made = place({ output: { name: "A" } })
        compare(names(), ["A"])
        made.output = null
        tryVerify(() => fake.live.length === 0)
        compare(made.surface, null)
    }

    function test_no_request_before_the_host_exists() {
        Surfaces.host = null
        Surfaces.windowSurfaces = false
        const made = place({ output: { name: "A" } })
        compare(fake.asked, [])
        compare(made.surface, null)
        Surfaces.host = fake
        Surfaces.windowSurfaces = true
        compare(fake.asked, ["A top 40"])
        verify(made.surface !== null)
    }

    // The shell holds the bars until the theme and the settings are known, so a bar is placed once.
    function test_a_held_bar_asks_nothing_until_it_is_let_go() {
        const made = place({ output: { name: "A" }, hold: true, preset: "fixed" })
        compare(fake.asked, [])
        made.position = "bottom"
        compare(fake.asked, [])
        made.hold = false
        compare(fake.asked, ["A bottom 32"])
    }

    function test_the_look_decides_the_edge_and_the_reserved_zone_data() {
        return [
            { tag: "fixed", set: { preset: "fixed" }, asked: "A top 32" },
            { tag: "floating bottom", set: { preset: "floating", position: "bottom" }, asked: "A bottom 40" },
            { tag: "islands s", set: { density: "s" }, asked: "A top 36" },
            { tag: "islands l bottom", set: { density: "l", position: "bottom" }, asked: "A bottom 48" }
        ]
    }

    function test_the_look_decides_the_edge_and_the_reserved_zone(data) {
        const made = place(Object.assign({ output: { name: "A" } }, data.set))
        compare(fake.asked, [data.asked])
        compare(made.surface.item.preset, made.preset)
    }

    function test_a_changed_look_replaces_the_surface_and_leaves_one() {
        const made = place({ output: { name: "A" } })
        made.preset = "fixed"
        tryCompare(fake, "asked", ["A top 40", "A top 32"])
        made.position = "bottom"
        tryCompare(fake, "asked", ["A top 40", "A top 32", "A bottom 32"])
        tryVerify(() => fake.live.length === 1)
        compare(fake.live[0].edge, "bottom")
    }
}
