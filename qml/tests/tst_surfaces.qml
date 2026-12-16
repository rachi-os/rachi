import QtQuick
import QtTest
import Rachi.Ui

// `Surfaces`: without a host no window surface is given; with one, a bar request reaches it unchanged.
TestCase {
    id: runner
    name: "surfaces"

    QtObject {
        id: fake
        property var asked: []
        function bar(output, edge, reserved, content) {
            asked.push([output, edge, reserved, content])
            return fake
        }
        function island(output, edge, content) {
            asked.push([output, edge, content])
            return fake
        }
    }

    Component { id: content; Item {} }

    function cleanup() {
        Surfaces.host = null
        Surfaces.windowSurfaces = false
    }

    function test_without_a_host_there_is_no_bar() {
        verify(!Surfaces.windowSurfaces)
        compare(Surfaces.bar("HEADLESS-1", "top", 40, content), null)
        compare(Surfaces.overlay(runner, content), null)
        compare(Surfaces.island("HEADLESS-1", "top", content), null)
    }

    // D-007: the surface an island opens in lies over the output and reserves nothing, so it has no thickness.
    function test_an_island_request_reaches_the_host_unchanged() {
        fake.asked = []
        Surfaces.host = fake
        Surfaces.windowSurfaces = true
        compare(Surfaces.island("HEADLESS-1", "bottom", content), fake)
        compare(fake.asked, [["HEADLESS-1", "bottom", content]])
    }

    function test_a_bar_request_reaches_the_host_unchanged() {
        Surfaces.host = fake
        Surfaces.windowSurfaces = true
        compare(Surfaces.bar("HEADLESS-1", "bottom", 40, content), fake)
        compare(fake.asked.length, 1)
        compare(fake.asked[0], ["HEADLESS-1", "bottom", 40, content])
    }
}
