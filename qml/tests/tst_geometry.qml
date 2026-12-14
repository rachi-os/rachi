import QtQuick
import QtTest
import "../Rachi/Ui/testing/geometry.js" as Geometry

TestCase {
    name: "geometry_helpers"
    when: windowShown
    width: 200
    height: 100

    Item {
        id: outer
        width: 100
        height: 50
        Rectangle {
            id: inner
            x: 10
            y: 5
            width: 20
            height: 20
        }
    }

    function test_rect_in_maps_to_space() {
        compare(Geometry.rectIn(inner, outer).x, 10)
        compare(Geometry.rectIn(inner, outer).width, 20)
    }

    function test_contains_and_overlaps() {
        verify(Geometry.contains(Geometry.rectIn(outer, outer), Geometry.rectIn(inner, outer)))
        verify(!Geometry.overlaps({ x: 0, y: 0, width: 5, height: 5 }, { x: 5, y: 0, width: 5, height: 5 }))
        verify(Geometry.atLeast(inner, 20, 20))
    }
}
