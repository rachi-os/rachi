import QtQuick
import QtTest
import Rachi.Ui
import Rachi.Ui.testing

// `Icon` (24.28): an icon of the set by name, at a token size, in the colour of a role; an unknown name is
// drawn as the set's replacement and reported.
GeometryCase {
    id: runner
    name: "icon"
    when: windowShown
    width: 200
    height: 100

    ThemeFixture { id: theme }

    Rtl {
        id: root
        anchors.fill: parent

        Icon { id: icon; name: "wifi" }
        Icon { id: arrow; name: "chevron-right" }
    }

    SignalSpy { id: missed; target: icon; signalName: "missing" }

    function init() {
        theme.load("dark")
        icon.name = "wifi"
        icon.size = Icon.M
        icon.tone = Icon.Inherit
        icon.mirror = Icon.Auto
        root.mirrored = false
        missed.clear()
    }

    function test_sizes_are_the_tokens_16_20_24() {
        const sizes = [[Icon.S, 16], [Icon.M, 20], [Icon.L, 24]]
        for (const [size, pixels] of sizes) {
            icon.size = size
            compare(icon.implicitWidth, pixels)
            compare(icon.implicitHeight, pixels)
            compare(icon.width, pixels)
        }
        compare(Theme.component.icon.size.m, 20)
    }

    function test_the_colour_is_a_role_and_follows_the_theme() {
        compare(icon.ink, Theme.color.fg.primary)
        icon.color = Theme.color.fg.secondary
        compare(icon.ink, Theme.color.fg.secondary)
        icon.tone = Icon.Muted
        compare(icon.ink, Theme.color.fg.muted)
        icon.tone = Icon.Accent
        compare(icon.ink, Theme.color.accent.fg)
        icon.tone = Icon.Danger
        compare(icon.ink, Theme.color.status.danger.fg)
        const dark = String(icon.ink)
        theme.load("light")
        verify(String(icon.ink) !== dark)
        compare(icon.ink, Theme.color.status.danger.fg)
        icon.color = Theme.color.fg.primary
    }

    function test_the_drawing_is_the_set_document_in_the_role_colour() {
        icon.tone = Icon.Accent
        const drawn = decodeURIComponent(String(icon.source))
        verify(drawn.startsWith("data:image/svg+xml;utf8,<svg "), drawn)
        verify(drawn.includes("M12 20h.01"), drawn)
        verify(drawn.includes('stroke="' + String(Theme.color.accent.fg) + '"'), drawn)
        verify(!drawn.includes("currentColor"))
        tryCompare(icon, "status", Image.Ready)
    }

    function test_an_unknown_name_is_drawn_as_the_replacement_and_reported() {
        icon.name = "no-such-icon"
        compare(missed.count, 1)
        compare(missed.signalArguments[0][0], "no-such-icon")
        verify(!icon.known)
        const drawn = decodeURIComponent(String(icon.source))
        verify(drawn.includes("M5 3a2 2 0 0 0-2 2"), "the replacement is the set's square-dashed")
        compare(icon.ink, Theme.color.status.warning.fg)
        tryCompare(icon, "status", Image.Ready)
        compare(icon.width, 20)
        icon.name = "wifi"
        verify(icon.known)
        compare(missed.count, 1)
    }

    function test_directional_icons_mirror_with_the_layout_and_others_do_not() {
        verify(!arrow.mirrored)
        root.mirrored = true
        verify(arrow.mirrored)
        verify(!icon.mirrored)
        arrow.mirror = Icon.Off
        verify(!arrow.mirrored)
        icon.mirror = Icon.On
        verify(icon.mirrored)
        arrow.mirror = Icon.Auto
    }

    function test_decorative_by_default_and_named_when_it_carries_meaning() {
        verify(icon.Accessible.ignored)
        icon.decorative = false
        icon.accessibleName = "Network"
        verify(!icon.Accessible.ignored)
        compare(icon.Accessible.name, "Network")
        compare(icon.Accessible.role, Accessible.Graphic)
        icon.decorative = true
    }
}
