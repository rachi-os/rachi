import QtQuick
import Rachi.Ui.testing
import "../Rachi/Ui/testing/checks.js" as Checks

GeometryCase {
    name: "testing_helpers"
    when: windowShown
    width: 300
    height: 200

    Item {
        id: stage
        width: 200
        height: 100

        Text {
            id: fits
            text: "Save"
            width: 100
        }
        Text {
            id: truncatedText
            text: "A rather long label that cannot fit"
            width: 40
            elide: Text.ElideRight
        }
        Text {
            id: clippedText
            text: "A rather long label that cannot fit"
            width: 40
        }
        Rectangle {
            id: small
            width: 20
            height: 20
        }
        Rectangle {
            id: tap24
            width: 24
            height: 24
        }
        Rectangle {
            id: tap44
            width: 44
            height: 44
        }
        Rectangle {
            id: inside
            x: 10
            y: 10
            width: 50
            height: 50
        }
        Rectangle {
            id: sticksOut
            x: 180
            y: 10
            width: 50
            height: 50
        }
        Rectangle {
            id: beside
            x: 70
            y: 10
            width: 50
            height: 50
        }
    }

    function test_not_truncated_passes_a_text_that_fits() {
        compare(Checks.truncation(fits), "")
        assertNotTruncated(fits)
    }

    function test_not_truncated_catches_an_elided_text() {
        verify(truncatedText.truncated)
        verify(Checks.truncation(truncatedText) !== "")
    }

    function test_not_truncated_catches_a_text_cut_without_elide() {
        verify(Checks.truncation(clippedText) !== "")
    }

    function test_inside_passes_and_catches() {
        compare(Checks.outside(inside, stage), "")
        assertInside(inside, stage)
        verify(Checks.outside(sticksOut, stage) !== "")
    }

    function test_no_overlap_passes_and_catches() {
        compare(Checks.overlap(inside, beside), "")
        assertNoOverlap(inside, beside)
        verify(Checks.overlap(inside, inside) !== "")
    }

    function test_hit_target_passes_at_the_minimum() {
        compare(Checks.smallTarget(tap24, 24), "")
        compare(Checks.smallTarget(tap44, 44), "")
        assertHitTarget(tap44, 44)
    }

    function test_hit_target_catches_20_px_and_a_24_px_touch_target() {
        verify(Checks.smallTarget(small, 24) !== "")
        verify(Checks.smallTarget(tap24, 44) !== "")
    }

    function test_hit_target_refuses_other_minima() {
        verify(Checks.smallTarget(tap44, 32).indexOf("24 or 44") >= 0)
    }
}
