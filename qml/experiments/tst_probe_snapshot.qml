import QtQuick
import QtTest
import Rachi.Ui
import "snapshot.js" as Snapshot

// Fixture-host side of same_component_same_result_on_core_and_fixture: the same three steps as
// apps/rachi-core-qml/tests/core_probe.qml, printed as SNAPSHOT lines for the Rust test to compare.
TestCase {
    id: testCase
    name: "probe_snapshot"
    when: windowShown
    width: 100
    height: 100

    readonly property url fixtures: Qt.resolvedUrl("fixtures/")

    FixtureHost { id: host }
    Probe { id: probe }

    function test_three_steps() {
        I18n.catalog = { hello: "Hello, { $name }" }
        verify(host.load(fixtures + "Theme.json"), host.error)
        console.log(Snapshot.take(0, true, probe))
        compare(probe.nestedBase.toString(), "#0b0d10")
        verify(host.load(fixtures + "Theme-light.json"), host.error)
        console.log(Snapshot.take(1, true, probe))
        compare(probe.nestedBase.toString(), "#f7f8fa")
        verify(!host.load(fixtures + "Theme-missing-key.json"))
        console.log(Snapshot.take(2, false, probe))
        compare(probe.nestedBase.toString(), "#f7f8fa")
        compare(probe.label, "Hello, Rachi")
    }
}
