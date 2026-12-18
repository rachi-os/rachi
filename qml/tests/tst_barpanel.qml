import QtQuick
import QtTest
import Rachi.Ui
import Rachi.Ui.testing

// `BarPanel` (24.22, D-005, D-006): three lanes of islands, three shapes, the height of the size token whatever
// is in it, the same geometry at every effect level, hiding by priority.
GeometryCase {
    id: runner
    name: "barpanel"
    when: windowShown
    // A test case is not visible by default, and an item that is not visible gets no pointer.
    visible: true
    width: 1000
    height: 120

    ThemeFixture { id: theme }

    component Module: Rectangle {
        property int barPriority: 0
        width: 60
        height: 16
        color: Theme.color.fg.muted
    }

    Rtl {
        id: root
        anchors.fill: parent

        Item { id: elsewhere; focus: true }

        BarPanel {
            id: bar
            anchors.left: parent.left
            anchors.right: parent.right
            accessibleName: "Bar, top"

            startItems: [
                BarPanel.Group {
                    id: workspaceGroup
                    tight: true
                    Module { id: workspaces; objectName: "workspaces"; barPriority: 9; width: 128; height: 24 }
                },
                Module { id: notifications; objectName: "notifications"; barPriority: 5 },
                Module { id: agents; objectName: "agents"; barPriority: 2; width: 100 }
            ]
            centerItems: [
                BarPanel.Group {
                    id: centerGroup
                    Module { id: clock; objectName: "clock"; barPriority: 9; width: 40 }
                    Module { id: date; objectName: "date"; barPriority: 3; width: 70 }
                }
            ]
            endItems: [
                Module { id: media; objectName: "media"; barPriority: 1; width: 120 },
                BarPanel.Group {
                    Module { id: microphone; objectName: "microphone"; barPriority: 9; width: 16 }
                    Module { id: layout; objectName: "layout"; barPriority: 4; width: 20 }
                    Module { id: network; objectName: "network"; barPriority: 6; width: 16 }
                    Module { id: volume; objectName: "volume"; barPriority: 7; width: 50 }
                    Module { id: battery; objectName: "battery"; barPriority: 8; width: 50 }
                }
            ]
        }
    }

    SignalSpy { id: overflowed; target: bar; signalName: "overflow" }

    readonly property var modules: [workspaces, notifications, agents, clock, date, media, microphone, layout, network, volume, battery]

    function settle() {
        root.width = runner.width
        waitForRendering(root, 30)
        wait(0)
    }

    function init() {
        theme.load("dark", "full")
        runner.width = 1000
        bar.kind = BarPanel.Islands
        bar.size = BarPanel.M
        bar.placement = BarPanel.Top
        bar.orientation = BarPanel.Horizontal
        root.mirrored = false
        settle()
        overflowed.clear()
    }

    function geometry() {
        const found = [[bar.width, bar.height, bar.band.x, bar.band.y, bar.band.width, bar.band.height]]
        for (const module of modules) {
            const at = module.mapToItem(bar, 0, 0)
            found.push([module.objectName, module.parent.shown, at.x, at.y])
        }
        for (const lane of [BarPanel.Start, BarPanel.Center, BarPanel.End])
            for (let index = 0; index < 3; index++)
                found.push(String(bar.islandRect(lane, index)))
        return JSON.stringify(found)
    }

    function shown() {
        return modules.filter(module => module.parent.shown).map(module => module.objectName)
    }

    function test_islands_follow_the_geometry_of_d006() {
        compare(bar.height, 40)
        compare(bar.thickness, 40)
        compare(bar.band.y, 8)
        compare(bar.band.height, 32)
        const first = bar.islandRect(BarPanel.Start, 0)
        compare([first.x, first.y, first.width, first.height], [8, 8, 128 + 4 + 4, 32])
        const second = bar.islandRect(BarPanel.Start, 1)
        compare([second.x, second.width], [8 + 136 + 8, 60 + 12 + 12])
        const center = bar.islandRect(BarPanel.Center, 0)
        compare(center.width, 12 + 40 + 12 + 70 + 12)
        compare(center.x + center.width / 2, 500)
        const last = bar.islandRect(BarPanel.End, 1)
        compare(last.x + last.width, 1000 - 8)
        compare(last.width, 12 + 16 + 20 + 16 + 50 + 50 + 4 * 12 + 12)
        compare(workspaces.mapToItem(bar, 0, 0).x, 12)
        compare(workspaces.mapToItem(bar, 0, 0).y, 8 + 4)
        compare(bar.islandRect(BarPanel.End, 7), null)
    }

    // D-007: an island is a black capsule with fully round ends, in both schemes and at every level of effects;
    // the band of `fixed` and `floating` keeps the look of D-005 and D-006.
    function test_an_island_is_a_black_capsule_and_the_band_is_not_data() {
        const rows = []
        for (const scheme of ["dark", "light"])
            for (const effects of ["full", "reduced", "none"])
                rows.push({ tag: scheme + " " + effects, scheme: scheme, effects: effects })
        return rows
    }

    function test_an_island_is_a_black_capsule_and_the_band_is_not(data) {
        theme.load(data.scheme, data.effects)
        settle()
        for (const size of [BarPanel.S, BarPanel.M, BarPanel.L]) {
            bar.size = size
            settle()
            const look = bar.islandLook(BarPanel.Center, 0)
            compare(look.color, "#000000")
            compare(look.color.a, 1)
            verify(look.radius >= bar.barHeight / 2, "fully round ends at height " + bar.barHeight)
            compare(look.border, 0)
        }
        bar.size = BarPanel.M
        bar.kind = BarPanel.Floating
        settle()
        const band = bar.bandLook()
        compare(band.radius, 12)
        compare(band.border, 1)
        compare(Qt.rgba(band.color.r, band.color.g, band.color.b, 1), Theme.color.bg.base)
        bar.kind = BarPanel.Fixed
        settle()
        compare(bar.bandLook().radius, 0)
    }

    // An island that opens says so when it is pressed, by pointer or by keyboard, with its lane, index and
    // section; one that does not open is silent, and a module with an area of its own keeps its click.
    function test_a_press_on_an_island_that_opens_is_reported() {
        const pressed = []
        const press = (lane, index, section) => pressed.push([lane, index, section])
        bar.islandPressed.connect(press)
        const center = bar.islandRect(BarPanel.Center, 0)
        const first = bar.islandRect(BarPanel.Start, 0)
        mouseClick(bar, center.x + 4, center.y + center.height / 2)
        compare(pressed, [], "no group opens yet")
        compare(bar.homes(), ({}), "no island opens")
        centerGroup.opens = true
        centerGroup.section = "clock"
        centerGroup.home = "center"
        centerGroup.accessibleName = "Open the clock"
        // The islands that open and are drawn now, by the id each is at home under.
        compare(bar.homes(), ({ center: true }))
        compare(bar.islandHome(BarPanel.Center, 0), "center")
        compare(bar.islandHome(BarPanel.Start, 0), "")
        compare(bar.islandIndex(BarPanel.Center, "center"), 0)
        compare(bar.islandIndex(BarPanel.Start, "center"), -1)
        const wide = [clock.width, date.width]
        clock.width = 0
        date.width = 0
        tryCompare(bar.islandItem(BarPanel.Center, 0), "width", 0)
        compare(bar.homes(), ({}), "an island with nothing to show is not on the bar")
        compare(bar.islandIndex(BarPanel.Center, "center"), -1)
        clock.width = wide[0]
        date.width = wide[1]
        tryVerify(() => bar.islandItem(BarPanel.Center, 0).width > 0)
        wait(600) // not the second half of a double click
        mouseClick(bar, center.x + 4, center.y + center.height / 2)
        mouseClick(bar, first.x + 2, first.y + first.height / 2)
        compare(pressed, [[BarPanel.Center, 0, "clock"]])
        mouseClick(bar, center.x + center.width / 2, center.y + center.height / 2)
        compare(pressed.length, 2, "a press on a module of the island counts")
        const button = bar.islandItem(BarPanel.Center, 0)
        compare(button.Accessible.role, Accessible.Button)
        compare(button.Accessible.name, "Open the clock")
        verify(button.activeFocusOnTab)
        button.forceActiveFocus()
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Space)
        compare(pressed.length, 4)
        verify(!bar.islandItem(BarPanel.Start, 0).activeFocusOnTab)
        // A press on the bar is said too, on an island that opens (before its own report) and wherever no
        // module takes it: what is open beside the bar closes on it.
        const order = []
        const any = () => order.push("press")
        const opened = () => order.push("island")
        bar.pressed.connect(any)
        bar.islandPressed.connect(opened)
        mouseClick(bar, center.x + 4, center.y + center.height / 2)
        compare(order, ["press", "island"])
        mouseClick(bar, 300, bar.height / 2)
        compare(order, ["press", "island", "press"], "a press on the wallpaper between the islands")
        mouseClick(bar, first.x + 2, first.y + first.height / 2)
        compare(order.length, 4, "a press on an island that does not open")
        compare(pressed.length, 5)
        bar.pressed.disconnect(any)
        bar.islandPressed.disconnect(opened)
        elsewhere.forceActiveFocus()
        bar.kind = BarPanel.Floating
        settle()
        mouseClick(bar, bar.width / 2, bar.height / 2)
        compare(pressed.length, 5, "a band has no island to open")
        elsewhere.forceActiveFocus()
        centerGroup.opens = false
        bar.islandPressed.disconnect(press)
    }

    function test_fixed_and_floating_are_one_band() {
        bar.kind = BarPanel.Fixed
        settle()
        compare([bar.height, bar.band.x, bar.band.y, bar.band.width, bar.band.height], [32, 0, 0, 1000, 32])
        compare(workspaces.mapToItem(bar, 0, 0).x, 12)
        compare(notifications.mapToItem(bar, 0, 0).x, 12 + 128 + 16)
        compare(battery.mapToItem(bar, 0, 0).x + battery.width, 1000 - 12)
        bar.kind = BarPanel.Floating
        settle()
        compare([bar.height, bar.band.x, bar.band.y, bar.band.width, bar.band.height], [40, 8, 8, 984, 32])
        compare(workspaces.mapToItem(bar, 0, 0).x, 8 + 12)
    }

    function test_sizes_take_the_height_and_text_size_of_the_tokens() {
        const sizes = [[BarPanel.S, 28, 12], [BarPanel.M, 32, 13], [BarPanel.L, 40, 15]]
        for (const [size, height, text] of sizes) {
            bar.size = size
            compare(bar.band.height, height)
            compare(bar.height, height + 8)
            compare(bar.textSize, text)
        }
    }

    function test_geometry_is_equal_across_effect_levels_data() {
        return [{ tag: "fixed", kind: BarPanel.Fixed }, { tag: "floating", kind: BarPanel.Floating }, { tag: "islands", kind: BarPanel.Islands }]
    }

    function test_geometry_is_equal_across_effect_levels(data) {
        bar.kind = data.kind
        settle()
        const full = geometry()
        compare(bar.surface.a, Theme.effects.opacity.bar)
        for (const level of ["reduced", "none"]) {
            theme.load("dark", level)
            settle()
            compare(geometry(), full, level)
            compare(bar.surface.a, 1, level + ": the background is opaque")
        }
    }

    function luminance(color) {
        const linear = channel => channel <= 0.04045 ? channel / 12.92 : Math.pow((channel + 0.055) / 1.055, 2.4)
        return 0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    // The colour the panel draws its surface with, laid over a backdrop, against a text role (WCAG).
    function contrastOver(backdrop, text, alpha) {
        const top = bar.surface
        const mixed = Qt.rgba(top.r * alpha + backdrop * (1 - alpha), top.g * alpha + backdrop * (1 - alpha), top.b * alpha + backdrop * (1 - alpha), 1)
        const pair = [luminance(mixed), luminance(text)].sort((first, second) => second - first)
        return (pair[0] + 0.05) / (pair[1] + 0.05)
    }

    function test_text_holds_contrast_on_the_surface_the_panel_draws_data() {
        return [{ tag: "dark", scheme: "dark" }, { tag: "light", scheme: "light" }]
    }

    // D-005, through the component: what `BarPanel` paints at full effects, over white and over black.
    function test_text_holds_contrast_on_the_surface_the_panel_draws(data) {
        theme.load(data.scheme, "full")
        compare(bar.surface.a, 0.9)
        compare(Qt.rgba(bar.surface.r, bar.surface.g, bar.surface.b, 1), Theme.color.bg.base)
        let lowestAtEightyFive = 99
        for (const text of [Theme.color.fg.primary, Theme.color.fg.secondary, Theme.color.fg.muted]) {
            for (const backdrop of [0, 1]) {
                const found = contrastOver(backdrop, text, bar.surface.a)
                verify(found >= 4.5, text + " over " + backdrop + ": " + found)
                lowestAtEightyFive = Math.min(lowestAtEightyFive, contrastOver(backdrop, text, 0.85))
            }
        }
        verify(lowestAtEightyFive < 4.5, "the bound no longer bites: " + lowestAtEightyFive)
    }

    function test_hiding_by_priority_keeps_bar_height() {
        const height = bar.height
        const widths = [1000, 900, 760, 640, 520, 420, 330, 240, 120]
        let before = shown().length
        compare(before, modules.length)
        for (const width of widths) {
            runner.width = width
            settle()
            compare(bar.height, height, "width " + width)
            verify(shown().length <= before, "width " + width)
            before = shown().length
            const lowestShown = Math.min(...modules.filter(module => module.parent.shown).map(module => module.barPriority), 99)
            for (const module of modules)
                verify(module.parent.shown || module.barPriority < lowestShown, module.objectName + " at " + width)
        }
        verify(before < modules.length)
    }

    function test_workspaces_clock_and_microphone_are_the_last_to_hide() {
        const last = ["workspaces", "clock", "microphone"]
        let seenWithOthersHidden = false
        for (let width = 1000; width >= 40; width -= 20) {
            runner.width = width
            settle()
            const now = shown()
            if (now.length > 0)
                verify(last.every(name => now.includes(name)), width + ": " + now)
            seenWithOthersHidden = seenWithOthersHidden || (now.length > 0 && now.length < modules.length)
        }
        verify(seenWithOthersHidden)
        compare(shown(), [])
        runner.width = 400
        settle()
        compare(shown().sort(), ["battery", "clock", "microphone", "workspaces"])
        const center = bar.islandRect(BarPanel.Center, 0)
        compare(center.x + center.width / 2, 200)
        compare(center.width, 12 + 40 + 12)
    }

    function test_overflow_names_the_hidden_modules() {
        runner.width = 640
        settle()
        tryVerify(() => overflowed.count > 0)
        const hidden = overflowed.signalArguments[overflowed.count - 1][0]
        compare(hidden.map(module => module.objectName).sort(), modules.filter(module => !module.parent.shown).map(module => module.objectName).sort())
        verify(hidden.length > 0)
        overflowed.clear()
        runner.width = 1000
        settle()
        tryVerify(() => overflowed.count > 0)
        compare(overflowed.signalArguments[overflowed.count - 1][0].length, 0)
    }

    function test_an_island_follows_its_content_without_moving_the_lanes() {
        const start = String(bar.islandRect(BarPanel.Start, 0))
        const end = String(bar.islandRect(BarPanel.End, 1))
        clock.width = 140
        settle()
        const center = bar.islandRect(BarPanel.Center, 0)
        compare(center.width, 12 + 140 + 12 + 70 + 12)
        compare(center.x + center.width / 2, 500)
        compare(String(bar.islandRect(BarPanel.Start, 0)), start)
        compare(String(bar.islandRect(BarPanel.End, 1)), end)
        compare(bar.height, 40)
        clock.width = 40
    }

    // Text has fractional widths; an island of them must still start and end on whole pixels, inside the inset.
    function test_fractional_module_widths_give_whole_pixel_islands() {
        bar.size = BarPanel.S
        const widths = [volume.width, battery.width, clock.width, notifications.width]
        volume.width = 50.4
        battery.width = 49.7
        clock.width = 40.3
        notifications.width = 60.6
        settle()
        for (const lane of [BarPanel.Start, BarPanel.Center, BarPanel.End]) {
            for (let index = 0; index < 3; index++) {
                const rect = bar.islandRect(lane, index)
                if (rect === null)
                    continue
                compare(rect.x, Math.round(rect.x), lane + "/" + index + " x")
                compare(rect.width, Math.round(rect.width), lane + "/" + index + " width")
            }
        }
        const last = bar.islandRect(BarPanel.End, 1)
        compare(last.x + last.width, 1000 - 8)
        compare(last.width, 12 + 16 + 20 + 16 + 51 + 50 + 4 * 12 + 12)
        const at = battery.mapToItem(bar, 0, 0)
        verify(at.x + battery.width <= 1000 - 8 - 12, "the last module stays inside the padding: " + (at.x + battery.width))
        volume.width = widths[0]
        battery.width = widths[1]
        clock.width = widths[2]
        notifications.width = widths[3]
    }

    function test_right_to_left_mirrors_the_lanes() {
        const ltr = workspaces.mapToItem(bar, 0, 0).x
        root.mirrored = true
        settle()
        compare(workspaces.mapToItem(bar, 0, 0).x + workspaces.width, 1000 - ltr)
        verify(battery.mapToItem(bar, 0, 0).x < 500)
        const center = bar.islandRect(BarPanel.Center, 0)
        compare(center.x + center.width / 2, 500)
        verify(date.mapToItem(bar, 0, 0).x < clock.mapToItem(bar, 0, 0).x)
    }

    function test_bottom_keeps_the_margin_on_the_screen_edge() {
        bar.placement = BarPanel.Bottom
        settle()
        compare(bar.height, 40)
        compare(bar.band.y, 0)
        compare(bar.band.height, 32)
    }

    function test_the_vertical_bar_is_refused_visibly() {
        ignoreWarning(/vertical orientation is not supported/)
        bar.orientation = BarPanel.Vertical
        settle()
        verify(!bar.supported)
        compare(shown(), [])
        compare(bar.height, 40)
        bar.orientation = BarPanel.Horizontal
    }

    function test_the_panel_is_a_named_toolbar() {
        compare(bar.Accessible.role, Accessible.ToolBar)
        compare(bar.Accessible.name, "Bar, top")
    }
}
