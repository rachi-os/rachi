import QtQuick
import QtTest
import Rachi.Ui

// The controls of a section of the live island (D-007): `IslandToggle`, a round button with a text under it
// that is on or off, and `IslandLevel`, a row with a level that is dragged. Neither keeps a state of its own:
// it shows what it is given and says what was asked (`toggled`, `moved`), so a press changes that control
// only when its source does.
TestCase {
    id: runner
    name: "island_controls"
    when: windowShown
    visible: true
    width: 400
    height: 300

    ThemeFixture { id: theme }

    Rtl {
        id: root
        anchors.fill: parent

        Rectangle {
            anchors.fill: parent
            color: Theme.color.island.bg
        }

        IslandToggle {
            id: toggle
            icon: "wifi"
            label: "Home"
            accessibleName: "Wi-Fi, Home"
        }

        IslandLevel {
            id: level
            y: 100
            width: 352
            icon: "volume-2"
            step: 0.05
            valueText: "45%"
            accessibleName: "Volume"
        }

        IslandLevel {
            id: named
            y: 160
            width: 352
            label: "Browser"
            valueText: "35%"
            accessibleName: "Browser"
        }
    }

    SignalSpy { id: toggled; target: toggle; signalName: "toggled" }
    SignalSpy { id: moved; target: level; signalName: "moved" }

    function init() {
        theme.load("dark", "none")
        root.mirrored = false
        toggle.checked = false
        level.value = 0.45
        named.value = 0.35
        toggled.clear()
        moved.clear()
    }

    function luminance(color) {
        const channel = value => value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4)
        return 0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
    }

    function contrast(text, surface) {
        const first = luminance(text)
        const second = luminance(surface)
        return (Math.max(first, second) + 0.05) / (Math.min(first, second) + 0.05)
    }

    function test_a_toggle_says_a_press_and_keeps_what_it_is_given() {
        const face = findChild(toggle, "face")
        compare(face.width, 44)
        compare(face.radius, 22)
        compare(toggle.Accessible.role, Accessible.Button)
        compare(toggle.Accessible.name, "Wi-Fi, Home")
        verify(toggle.Accessible.checkable)
        verify(!toggle.Accessible.checked)
        verify(toggle.activeFocusOnTab)
        mouseClick(toggle)
        compare(toggled.count, 1)
        verify(!toggle.checked, "the source decides, not the press")
        toggle.checked = true
        verify(toggle.Accessible.checked)
        compare(face.color, Theme.color.island.selected)
        toggle.forceActiveFocus()
        keyClick(Qt.Key_Space)
        keyClick(Qt.Key_Return)
        compare(toggled.count, 3)
        compare(findChild(toggle, "label").text, "Home")
    }

    function test_a_toggle_holds_contrast_on_and_off() {
        const face = findChild(toggle, "face")
        const ink = findChild(toggle, "glyph")
        verify(contrast(ink.color, Theme.color.island.bg) >= 4.5, "off: the icon on the raised face over black")
        verify(contrast(findChild(toggle, "label").color, Theme.color.island.bg) >= 4.5)
        toggle.checked = true
        verify(contrast(ink.color, face.color) >= 4.5, "on: the icon on the white face")
    }

    function test_a_level_shows_its_value_and_says_where_it_is_dragged() {
        const track = findChild(level, "track")
        const fill = findChild(level, "fill")
        compare(fill.width, Math.round(track.width * 0.45))
        compare(level.Accessible.role, Accessible.Slider)
        compare(level.Accessible.name, "Volume")
        const number = findChild(level, "value")
        compare(number.text, "45%")
        // The value has a column of its own, whatever the width of a digit: the track ends before it.
        compare(number.width, 44)
        compare(number.mapToItem(level, 0, 0).x, level.width - 44)
        compare(track.mapToItem(level, 0, 0).x + track.width, level.width - 44 - 12)
        const origin = track.mapToItem(level, 0, 0)
        mouseClick(level, origin.x + track.width * 0.75, origin.y + track.height / 2)
        compare(moved.count, 1)
        fuzzyCompare(moved.signalArguments[0][0], 0.75, 0.01)
        compare(level.value, 0.45, "the source decides")
        mousePress(level, origin.x + track.width * 0.5, origin.y)
        mouseMove(level, origin.x + track.width * 2, origin.y)
        mouseRelease(level, origin.x + track.width * 2, origin.y)
        compare(moved.signalArguments[moved.count - 1][0], 1, "never past the end")
        moved.clear()
        level.forceActiveFocus()
        keyClick(Qt.Key_Right)
        fuzzyCompare(moved.signalArguments[0][0], 0.5, 0.001)
        keyClick(Qt.Key_Left)
        fuzzyCompare(moved.signalArguments[1][0], 0.4, 0.001)
        level.value = 1.4
        compare(fill.width, track.width, "an amplified level fills the track and no more")
    }

    function test_a_level_with_a_name_has_no_icon_and_one_column_of_names() {
        compare(findChild(named, "name").text, "Browser")
        compare(findChild(named, "name").width, 82)
        compare(findChild(level, "name"), null)
        const first = findChild(level, "track")
        verify(first.width > 200)
    }

    function test_right_to_left_fills_from_the_other_end() {
        root.mirrored = true
        const track = findChild(level, "track")
        const fill = findChild(level, "fill")
        const edge = fill.mapToItem(track, 0, 0).x
        compare(edge + fill.width, track.width)
        const origin = track.mapToItem(level, 0, 0)
        mouseClick(level, origin.x + track.width * 0.75, origin.y + track.height / 2)
        fuzzyCompare(moved.signalArguments[0][0], 0.25, 0.01)
    }
}
