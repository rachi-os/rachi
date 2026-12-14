import QtQuick
import "matrix.js" as Matrix

// Test code, not part of Rachi.Ui: runs a check over state x size x scale x language-direction (17.2 view 1).
//
// What it sets, and only through what the subject, the host and the I18n singleton offer:
//   state      subject.state
//   size       subject[sizeProperty] (default "size")
//   direction  host.mirrored (the host binds LayoutMirroring.enabled/childrenInherit to it; T12 gives the real root helper);
//              a host without that property can run ltr only, rtl cases are skipped
//   language   i18n.language and i18n.catalog = catalogs[language]; no catalog for a language -> the case is skipped
//   scale      host.scaleFactor; a host without that property can run scale 1 only, 1.5 and 2 are skipped
// A case that cannot be applied is listed in `skipped` with its reason and a warning per reason says how many were skipped; it is never
// run as if it were applied.
GeometryCase {
    id: matrixCase

    property var host
    property Item subject
    property var i18n: null
    property var catalogs: ({})
    property string sizeProperty: "size"
    property var skipped: []
    property int ran: 0

    function skipReason(entry) {
        if (entry.scale !== 1 && host.scaleFactor === undefined)
            return "the host has no scaleFactor property"
        if (entry.pair.direction === "rtl" && host.mirrored === undefined)
            return "the host has no mirrored property"
        if (i18n === null || catalogs[entry.pair.language] === undefined)
            return "no catalog for language " + entry.pair.language
        return ""
    }

    function apply(entry) {
        subject.state = entry.state
        if (entry.size !== undefined)
            subject[sizeProperty] = entry.size
        if (host.scaleFactor !== undefined)
            host.scaleFactor = entry.scale
        i18n.language = entry.pair.language
        i18n.catalog = catalogs[entry.pair.language]
        if (host.mirrored !== undefined)
            host.mirrored = entry.pair.direction === "rtl"
    }

    // check(entry) runs after each applied case and asserts through assertNotTruncated and the others.
    function runMatrix(states, sizes, check) {
        skipped = []
        ran = 0
        for (const entry of Matrix.cases(states, sizes)) {
            const reason = skipReason(entry)
            if (reason !== "") {
                skipped.push(entry.name + ": " + reason)
                continue
            }
            apply(entry)
            check(entry)
            ran += 1
        }
        reportSkips()
    }

    function reportSkips() {
        const counts = {}
        for (const line of skipped) {
            const reason = line.substring(line.indexOf(": ") + 2)
            counts[reason] = (counts[reason] || 0) + 1
        }
        for (const reason in counts)
            console.warn("matrix SKIP " + counts[reason] + " of " + (ran + skipped.length) + " cases: " + reason)
    }
}
