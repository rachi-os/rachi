import QtQuick
import QtTest
import Rachi.Ui
import Rachi.Ui.testing
import "../experiments" as Experiments
import "../tests" as Tests

// The gallery skeleton, offscreen: it lists a page for every component of `Rachi.Ui`, takes its texts from the
// catalogs built of its `.ftl` (fixtures/<lang>.json, `rachi i18n build`) and its colours and sizes from the
// fixture theme, and follows a change of language or theme without being made again.
GeometryCase {
    id: runner
    name: "gallery"
    when: windowShown
    width: 320
    height: 240

    // The fixture host fills `Theme` and is the one place of the tests that reads a file.
    Experiments.FixtureHost { id: themeHost }
    Tests.ThemeFixture { id: fullTheme }

    ListModel { id: otherPages }

    Gallery {
        id: gallery
        anchors.fill: parent
    }

    function speak(language) {
        const built = themeHost.readJson(Qt.resolvedUrl("fixtures/" + language + ".json"))
        I18n.plurals = built.plurals
        I18n.catalog = built.messages
        I18n.language = built.lang
        gallery.language = built.lang
    }

    // The components a page is owed to: every type of the module that is not one of its interface singletons.
    function components() {
        return themeHost.readText(Qt.resolvedUrl("../Rachi/Ui/qmldir")).split("\n").map(line => line.trim().split(/\s+/))
            .filter(words => words.length === 3 && words[2].endsWith(".qml")).map(words => words[0]).sort()
    }

    function listed() {
        const names = []
        for (let index = 0; index < gallery.pages.count; index++)
            names.push(gallery.pages.get(index).component)
        return names.sort()
    }

    function init() {
        verify(themeHost.load(Qt.resolvedUrl("../experiments/fixtures/Theme.json")), themeHost.error)
        speak("en")
    }

    function cleanup() {
        I18n.plurals = {}
        I18n.catalog = {}
        I18n.language = ""
    }

    function test_every_component_has_a_page_and_no_page_is_without_one() {
        verify(components().length > 0)
        compare(listed(), components())
        compare(gallery.pageItems.count, components().length)
    }

    Loader { id: pageLoader }

    // A component that draws has a page file that loads; only `Rtl`, which draws nothing, has none.
    function test_every_drawing_component_has_a_page_that_loads() {
        fullTheme.load("dark")
        for (let index = 0; index < gallery.pages.count; index++) {
            const entry = gallery.pages.get(index)
            if (entry.component === "Rtl")
                continue
            compare(entry.page, entry.component + "Page.qml")
            if (entry.component === "BarPanel")
                ignoreWarning(/vertical orientation is not supported/)
            pageLoader.source = Qt.resolvedUrl("pages/" + entry.page)
            compare(pageLoader.status, Loader.Ready, entry.page)
            verify((pageLoader.item as Item).implicitHeight > 0, entry.page)
            pageLoader.source = ""
        }
    }

    function test_texts_come_from_the_catalog_and_follow_the_language() {
        compare(gallery.titleText, "Rachi.Ui gallery")
        compare(gallery.countText, "3 pages")
        speak("ru")
        compare(gallery.titleText, "Галерея Rachi.Ui")
        compare(gallery.countText, "3 страницы")
    }

    function test_the_count_follows_the_pages_in_plural() {
        const shipped = gallery.pages
        const model = otherPages
        model.clear()
        gallery.pages = model
        compare(gallery.countText, "No page yet")
        speak("ru")
        for (const name of ["First", "Second", "Third"])
            model.append({ component: name })
        compare(gallery.countText, "3 страницы")
        model.append({ component: "Fourth" })
        model.append({ component: "Fifth" })
        compare(gallery.countText, "5 страниц")
        gallery.pages = shipped
    }

    function test_colours_and_sizes_are_tokens_and_follow_the_theme() {
        const row = gallery.pageItems.itemAt(0) as Text
        compare(row.text, "Rtl")
        compare(row.color, Theme.color.fg.primary)
        compare(row.font.pixelSize, Theme.type.size.body)
        compare(row.mapToItem(gallery, 0, 0).x, Theme.space.m)
        const dark = String(row.color)
        verify(themeHost.load(Qt.resolvedUrl("../experiments/fixtures/Theme-light.json")), themeHost.error)
        verify(String(row.color) !== dark)
        compare(row.color, Theme.color.fg.primary)
    }

    function test_nothing_is_truncated_or_leaves_the_window() {
        speak("ru")
        for (let index = 0; index < gallery.pageItems.count; index++) {
            assertNotTruncated(gallery.pageItems.itemAt(index))
            assertInside(gallery.pageItems.itemAt(index), gallery)
        }
    }

    function test_a_right_to_left_language_mirrors_the_gallery() {
        verify(!gallery.mirrored)
        gallery.language = "ar-XB"
        verify(gallery.mirrored)
    }

    function test_an_unknown_text_is_shown_as_its_id() {
        I18n.catalog = {}
        compare(gallery.titleText, "gallery-title")
        compare(gallery.countText, "gallery-pages")
    }
}
