.pragma library
.import "geometry.js" as Geometry

// The geometry checks of 17.2 view 1 as plain functions: each returns "" when the item passes, else the
// reason. GeometryCase turns a reason into a test failure; the tests of the helpers read the reason.

const TOLERANCE = 0.01
const HIT_TARGETS = [24, 44]

function truncation(item) {
    if (item.truncated === true)
        return "text is elided or cut by maximumLineCount: " + item.text
    if (item.contentWidth > item.width + TOLERANCE || item.contentHeight > item.height + TOLERANCE)
        return "text " + item.contentWidth + "x" + item.contentHeight + " does not fit " + item.width + "x" + item.height + ": " + item.text
    return ""
}

function outside(item, parent) {
    const inner = Geometry.rectIn(item, parent)
    if (Geometry.contains(Geometry.rectIn(parent, parent), inner))
        return ""
    return "item at " + inner.x + "," + inner.y + " " + inner.width + "x" + inner.height + " leaves its parent " + parent.width + "x" + parent.height
}

function overlap(first, second) {
    if (!Geometry.overlaps(Geometry.rectIn(first, null), Geometry.rectIn(second, null)))
        return ""
    return "the two items overlap"
}

function smallTarget(item, minimum) {
    if (HIT_TARGETS.indexOf(minimum) < 0)
        return "hit target minimum must be 24 or 44, not " + minimum
    if (Geometry.atLeast(item, minimum, minimum))
        return ""
    return "hit target " + item.width + "x" + item.height + " is below " + minimum + "x" + minimum
}
