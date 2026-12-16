import QtQuick
import QtTest
import Rachi.Ui
import Rachi.Ui.testing

// `Badge` (24.14): a count in a capsule or a dot, in the colours of a tone, sized by existing tokens.
GeometryCase {
    id: runner
    name: "badge"
    when: windowShown
    visible: true
    width: 300
    height: 100

    ThemeFixture { id: theme }

    Rtl {
        id: root
        anchors.fill: parent

        Row {
            id: carrier
            Rectangle { id: before; width: 40; height: 20 }
            Badge { id: badge; value: 3 }
            Rectangle { id: after; width: 40; height: 20 }
        }
        MouseArea { id: under; anchors.fill: parent }
    }

    SignalSpy { id: clicks; target: under; signalName: "clicked" }

    function init() {
        theme.load("dark")
        I18n.catalog = { "badge-over-max": "{ $max }+" }
        I18n.language = "en"
        badge.kind = Badge.Count
        badge.tone = Badge.Neutral
        badge.size = Badge.M
        badge.value = 3
        badge.max = 0
        badge.hideZero = true
        badge.accessibleName = ""
        clicks.clear()
    }

    function test_sizes_come_from_existing_tokens() {
        compare(badge.height, Theme.space.xl + Theme.space.xs)
        compare(badge.width, badge.height, "one digit is a circle")
        compare(badge.label.font.pixelSize, Theme.type.size.bodyS)
        badge.size = Badge.S
        compare(badge.height, Theme.space.xl)
        compare(badge.label.font.pixelSize, Theme.type.size.caption)
        badge.kind = Badge.Dot
        compare([badge.width, badge.height], [Theme.space.s, Theme.space.s])
        badge.size = Badge.M
        compare([badge.width, badge.height], [Theme.space.m, Theme.space.m])
    }

    function test_the_capsule_grows_with_the_number_and_never_cuts_it() {
        const one = badge.width
        badge.value = 1234
        verify(badge.width > one)
        compare(badge.height, Theme.space.xl + Theme.space.xs)
        assertNotTruncated(badge.label)
        verify(badge.label.implicitWidth <= badge.width - 2 * Theme.space.s + 0.01)
        compare(badge.width, Math.round(badge.width))
    }

    function test_tones_are_role_pairs_and_follow_the_theme_data() {
        return [
            { tag: "neutral", tone: Badge.Neutral, fill: () => Theme.color.bg.overlay, ink: () => Theme.color.fg.primary },
            { tag: "accent", tone: Badge.Accent, fill: () => Theme.color.accent.bg, ink: () => Theme.color.fg.onAccent },
            { tag: "success", tone: Badge.Success, fill: () => Theme.color.status.success.bg, ink: () => Theme.color.fg.onAccent },
            { tag: "warning", tone: Badge.Warning, fill: () => Theme.color.status.warning.bg, ink: () => Theme.color.fg.onAccent },
            { tag: "danger", tone: Badge.Danger, fill: () => Theme.color.status.danger.bg, ink: () => Theme.color.fg.onAccent }
        ]
    }

    function test_tones_are_role_pairs_and_follow_the_theme(data) {
        badge.tone = data.tone
        compare(badge.fill, data.fill())
        compare(badge.label.color, data.ink())
        theme.load("light")
        compare(badge.fill, data.fill())
        compare(badge.label.color, data.ink())
    }

    function test_above_the_limit_shows_the_limit_and_names_the_exact_number() {
        badge.max = 99
        badge.value = 99
        compare(badge.label.text, "99")
        badge.value = 250
        compare(badge.label.text, "99+")
        compare(badge.Accessible.name, "250")
        badge.accessibleName = "250 unread"
        compare(badge.Accessible.name, "250 unread")
        compare(badge.Accessible.role, Accessible.StaticText)
        badge.max = 0
        compare(badge.label.text, "250")
    }

    function test_zero_takes_no_place_unless_asked() {
        const place = after.x
        badge.value = 0
        verify(!badge.shown)
        compare(badge.width, 0)
        waitForRendering(root, 30)
        compare(after.x, place - (Theme.space.xl + Theme.space.xs))
        badge.hideZero = false
        verify(badge.shown)
        compare(badge.label.text, "0")
    }

    function test_a_number_that_is_not_a_count_hides_the_badge_and_warns() {
        ignoreWarning(/Badge: value -2 is not a count/)
        badge.value = -2
        verify(!badge.shown)
        compare(badge.width, 0)
    }

    function test_a_click_goes_through_to_the_carrier() {
        const at = badge.mapToItem(root, badge.width / 2, badge.height / 2)
        mouseClick(root, at.x, at.y)
        compare(clicks.count, 1)
        verify(!badge.activeFocusOnTab)
    }
}
