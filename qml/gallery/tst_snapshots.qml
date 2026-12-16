import QtQuick
import QtTest
import Rachi.Ui
import "../tests" as Tests
import "pages" as Pages

// Review snapshots of the gallery pages (17.2 view 2): offscreen, software, the effect levels `none` and
// `reduced`. They are written to design/exports/<component>/<id>.png, which the repository does not keep;
// nothing is compared here. A page that cannot be drawn is the failure; a picture that cannot be written
// (the directory does not exist) is a skip that says so.
TestCase {
    id: runner
    name: "gallery_snapshots"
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

    function snap(component, id) {
        const shown = page.item as Item
        root.height = shown.implicitHeight
        page.height = shown.implicitHeight
        waitForRendering(root, 200)
        wait(50)
        let grabbed = null
        let saved = false
        const target = Qt.resolvedUrl("../../design/exports/" + component + "/" + id + ".png")
        verify(shown.grabToImage(result => { saved = result.saveToFile(target); grabbed = result }), id)
        tryVerify(() => grabbed !== null, 5000, id)
        // The directory is not kept by the repository: without it the page was still drawn, only not written.
        if (!saved)
            skip("not written: make the directory design/exports/" + component + " to get the picture")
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
}
