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
    }

    QtObject {
        id: fakeSources
        property var clock: QtObject { property bool available: true; property date now: new Date(2026, 11, 16, 14, 32, 0) }
        property var desktop: QtObject {
            property bool available: true
            property var workspaces: [{ id: 1, name: null, output: "A", active: true, windows: [] }, { id: 2, name: null, output: "B", active: true, windows: [] }, { id: 3, name: null, output: "B", active: false, windows: [] }]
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
