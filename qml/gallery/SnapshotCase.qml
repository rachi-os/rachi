import QtQuick
import QtTest
import Rachi.Ui
import "../tests" as Tests
import "pages" as Pages

// The review snapshots of the gallery pages (17.2 view 2): offscreen, software; which page in which state is
// listed here once. As a test (tst_snapshots.qml) every page is drawn in every listed state and grabbed, and
// nothing is written. `mise run design:export` runs the same list with `write` and puts the pictures into
// design/exports/<Component>/<id>.png, which the repository does not keep. Nothing is compared yet.
TestCase {
    id: runner
    name: "gallery_snapshots"

    // false: the pages are drawn and nothing is written (the test). true: the pictures are written (design:export).
    property bool write: false
    when: windowShown
    visible: true
    width: 1280
    height: 720

    Tests.ThemeFixture { id: theme }

    Rtl {
        id: root
        width: runner.width

        Loader { id: page; width: parent.width }
    }

    Component { id: barPage; Pages.BarPanelPage {} }
    Component { id: iconPage; Pages.IconPage {} }
    Component { id: badgePage; Pages.BadgePage {} }

    function snap(component, id) {
        const shown = page.item as Item
        root.height = shown.implicitHeight
        page.height = shown.implicitHeight
        waitForRendering(root, 200)
        wait(50)
        let grabbed = null
        let saved = false
        const target = Qt.resolvedUrl("../../design/exports/" + component + "/" + id + ".png")
        verify(shown.grabToImage(result => { saved = runner.write && result.saveToFile(target); grabbed = result }), id)
        tryVerify(() => grabbed !== null, 5000, id)
        verify(saved || !runner.write, "not written: " + target)
    }

    function test_bar_panel_data() {
        return [
            { tag: "dark-none-dusk-busy-ltr", scheme: "dark", effects: "none", backdrop: "dusk", busy: true, rtl: false },
            { tag: "dark-reduced-white-rest-ltr", scheme: "dark", effects: "reduced", backdrop: "white", busy: false, rtl: false },
            { tag: "dark-none-black-busy-rtl", scheme: "dark", effects: "none", backdrop: "black", busy: true, rtl: true },
            { tag: "light-none-dusk-busy-ltr", scheme: "light", effects: "none", backdrop: "dusk", busy: true, rtl: false },
            { tag: "light-reduced-black-rest-rtl", scheme: "light", effects: "reduced", backdrop: "black", busy: false, rtl: true },
            { tag: "light-none-white-busy-ltr", scheme: "light", effects: "none", backdrop: "white", busy: true, rtl: false },
            { tag: "dark-full-dusk-busy-ltr", scheme: "dark", effects: "full", backdrop: "dusk", busy: true, rtl: false },
            { tag: "light-full-white-busy-ltr", scheme: "light", effects: "full", backdrop: "white", busy: true, rtl: false }
        ]
    }

    function test_bar_panel(data) {
        theme.load(data.scheme, data.effects)
        root.mirrored = data.rtl
        page.sourceComponent = barPage
        const bars = page.item as Pages.BarPanelPage
        bars.backdrop = data.backdrop
        bars.busy = data.busy
        snap("BarPanel", data.tag)
    }

    function test_icon_data() {
        return [
            { tag: "dark-ltr", scheme: "dark", rtl: false },
            { tag: "light-ltr", scheme: "light", rtl: false },
            { tag: "dark-rtl", scheme: "dark", rtl: true },
            { tag: "light-rtl", scheme: "light", rtl: true }
        ]
    }

    function test_icon(data) {
        theme.load(data.scheme, "none")
        root.mirrored = data.rtl
        page.sourceComponent = iconPage
        snap("Icon", data.tag)
    }

    function test_badge_data() {
        return test_icon_data()
    }

    function test_badge(data) {
        theme.load(data.scheme, "none")
        root.mirrored = data.rtl
        I18n.catalog = ({ "badge-over-max": "{ $max }+", "gallery-badge-row": "Unread messages", "gallery-badge-new": "New" })
        page.sourceComponent = badgePage
        snap("Badge", data.tag)
    }
}
