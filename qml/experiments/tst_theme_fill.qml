import QtQuick
import QtTest
import Rachi.Ui

TestCase {
    id: testCase
    name: "theme_fill"
    when: windowShown
    width: 100
    height: 100

    readonly property url fixtures: Qt.resolvedUrl("fixtures/")

    Component { id: hostComponent; FixtureHost {} }
    Component { id: probeComponent; Probe {} }
    Component {
        id: mapComponent
        QtObject {
            property var tokens: null
        }
    }

    Component {
        id: mapReaderComponent
        Item {
            property var source
            property var value: source ? source.tokens.color.fg.primary : undefined
        }
    }

    function createHost(bindingFill) {
        const host = createTemporaryObject(hostComponent, testCase, { bindingFill: bindingFill })
        verify(host !== null)
        return host
    }

    function init() {
        I18n.language = ""
        I18n.catalog = {}
    }

    function test_fixture_fills_theme_live() {
        const host = createHost(false)
        const probe = createTemporaryObject(probeComponent, testCase)
        verify(host.load(fixtures + "Theme.json"), host.error)
        compare(probe.nestedBase.toString(), "#0b0d10")
        compare(probe.nestedSpace, 8)
        compare(probe.scheme, "dark")
        verify(host.load(fixtures + "Theme-light.json"), host.error)
        compare(probe.nestedBase.toString(), "#f7f8fa")
        compare(probe.nestedSpace, 10)
        compare(probe.scheme, "light")
    }

    function test_missing_theme_key_is_load_error() {
        const host = createHost(false)
        verify(host.load(fixtures + "Theme-light.json"), host.error)
        verify(!host.load(fixtures + "Theme-missing-key.json"))
        verify(host.error.indexOf("color.fg.primary") >= 0, host.error)
        compare(Theme.ui.scheme, "light")
        compare(Theme.space.m, 10)
    }

    function test_binding_fill_is_live_in_nested_items() {
        const host = createHost(true)
        const probe = createTemporaryObject(probeComponent, testCase)
        verify(host.load(fixtures + "Theme.json"), host.error)
        compare(probe.nestedBase.toString(), "#0b0d10")
        verify(host.load(fixtures + "Theme-light.json"), host.error)
        compare(probe.nestedBase.toString(), "#f7f8fa")
        compare(probe.nestedSpace, 10)
    }

    function test_binding_fill_missing_key_without_validation() {
        const host = createHost(true)
        verify(host.load(fixtures + "Theme.json"), host.error)
        const primaryBefore = Theme.color.fg.primary.toString()
        ignoreWarning(new RegExp("Could not find any constructor for value type QQuickColorValueType"))
        host.tokens = host.readJson(fixtures + "Theme-missing-key.json")
        compare(Theme.color.fg.primary.toString(), primaryBefore)
    }

    function test_call_fill_without_validation_throws_on_undefined() {
        let thrown = ""
        try {
            Theme.color.fg.primary = undefined
        } catch (failure) {
            thrown = failure.message
        }
        verify(thrown !== "", "assigning undefined to a color property did not throw")
    }

    function test_map_fill_is_live_but_missing_leaf_is_silent() {
        const host = createHost(false)
        const map = createTemporaryObject(mapComponent, testCase)
        map.tokens = host.readJson(fixtures + "Theme.json")
        const probe = createTemporaryObject(mapReaderComponent, testCase, { source: map })
        compare(probe.value, "#F2F4F7")
        map.tokens = host.readJson(fixtures + "Theme-missing-key.json")
        compare(probe.value, undefined)
    }

    function test_i18n_t_is_live_on_language_and_catalog_change() {
        const probe = createTemporaryObject(probeComponent, testCase)
        compare(probe.label, "hello")
        I18n.catalog = { hello: "Hello, { $name }" }
        compare(probe.label, "Hello, Rachi")
        I18n.catalog = { hello: "Privet, { $name }" }
        compare(probe.label, "Privet, Rachi")
    }
}
