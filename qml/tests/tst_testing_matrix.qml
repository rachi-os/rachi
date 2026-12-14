import QtQuick
import Rachi.Ui.testing
import "../Rachi/Ui/testing/matrix.js" as Matrix

MatrixCase {
    id: runner
    name: "testing_matrix"
    when: windowShown
    width: 300
    height: 200

    QtObject {
        id: fakeI18n
        property string language
        property var catalog: ({})
    }

    Item {
        id: plainHost
        width: 200
        height: 100
    }

    Item {
        id: fullHost
        width: 200
        height: 100
        property real scaleFactor: 1
        property bool mirrored: false
    }

    Item {
        id: subjectItem
        property int size: 0
        states: [State { name: "idle" }, State { name: "busy" }]
    }

    function test_the_matrix_is_the_full_product_of_the_allowed_pairs() {
        const all = Matrix.cases(["idle", "busy"], [0, 1, 2])
        compare(all.length, 2 * 3 * 3 * 5)
        const names = Matrix.PAIRS.map(Matrix.pairName)
        compare(names, ["ru-ltr", "en-ltr", "en-XA-ltr", "en-rtl", "ar-XB-rtl"])
    }

    function test_a_plain_host_runs_only_scale_1_ltr_with_catalogs_and_lists_the_rest_as_skipped() {
        runner.host = plainHost
        runner.subject = subjectItem
        runner.i18n = fakeI18n
        runner.catalogs = { ru: { x: "ru" }, en: { x: "en" } }
        const seen = []
        runMatrix(["idle", "busy"], [0, 1], function (entry) { seen.push(entry.name) })
        compare(seen, ["idle/0/1x/ru-ltr", "idle/0/1x/en-ltr", "idle/1/1x/ru-ltr", "idle/1/1x/en-ltr", "busy/0/1x/ru-ltr", "busy/0/1x/en-ltr", "busy/1/1x/ru-ltr", "busy/1/1x/en-ltr"])
        compare(ran, 8)
        compare(ran + skipped.length, 2 * 2 * 3 * 5)
        verify(skipped.indexOf("idle/0/1x/en-XA-ltr: no catalog for language en-XA") >= 0)
        verify(skipped.indexOf("idle/0/1x/en-rtl: the host has no mirrored property") >= 0)
        verify(skipped.indexOf("idle/0/1.5x/ru-ltr: the host has no scaleFactor property") >= 0)
    }

    function test_a_full_host_applies_every_axis_it_has_catalogs_for() {
        runner.host = fullHost
        runner.subject = subjectItem
        runner.i18n = fakeI18n
        runner.catalogs = { ru: { x: "ru" }, en: { x: "en" } }
        const applied = []
        runMatrix(["busy"], [2], function (entry) {
            applied.push([subjectItem.state, subjectItem.size, fullHost.scaleFactor, fakeI18n.language, fullHost.mirrored].join("|"))
        })
        compare(ran, 3 * 3)
        compare(applied[0], "busy|2|1|ru|false")
        verify(applied.indexOf("busy|2|2|en|true") >= 0)
        verify(skipped.every(function (line) { return line.indexOf("no catalog") > 0 }))
        compare(skipped.length, 3 * 2)
    }
}
