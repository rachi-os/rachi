import QtQuick
import QtTest
import "checks.js" as Checks

// Test code, not part of Rachi.Ui: geometry assertions for qmltest (17.2 view 1).
TestCase {
    function failOn(reason) {
        if (reason !== "")
            fail(reason)
    }

    function assertNotTruncated(text) {
        failOn(Checks.truncation(text))
    }

    function assertInside(item, parent) {
        failOn(Checks.outside(item, parent))
    }

    function assertNoOverlap(first, second) {
        failOn(Checks.overlap(first, second))
    }

    function assertHitTarget(item, minimum) {
        failOn(Checks.smallTarget(item, minimum))
    }
}
