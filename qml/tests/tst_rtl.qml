import QtQuick
import QtTest
import Rachi.Ui
import Rachi.Ui.testing

MatrixCase {
    id: runner
    name: "rtl"
    when: windowShown
    width: 300
    height: 200

    QtObject {
        id: fakeI18n
        property string language
        property var catalog: ({})
    }

    Rtl {
        id: rootHelper
        width: 200
        height: 100
        language: fakeI18n.language

        Rectangle {
            id: startBox
            width: 20
            height: 10
            anchors.left: parent.left
        }
    }

    Item {
        id: subjectItem
        property int size: 0
        states: [State { name: "idle" }]
    }

    function test_rtl_languages_mirror_and_the_others_do_not() {
        const cases = { ar: true, "ar-XB": true, he: true, fa: true, ur: true, "ar-EG": true, en: false, ru: false, "en-XA": false, arn: false, "": false }
        for (const tag in cases) {
            rootHelper.language = tag
            compare(rootHelper.rightToLeft, cases[tag], tag)
        }
    }

    function test_the_helper_mirrors_children_and_follows_the_language() {
        rootHelper.language = "ru"
        compare(startBox.x, 0)
        rootHelper.language = "ar-XB"
        compare(startBox.x, rootHelper.width - startBox.width)
        rootHelper.language = "en"
        compare(startBox.x, 0)
    }

    function test_the_matrix_runs_its_rtl_cases_on_the_helper() {
        runner.host = rootHelper
        runner.subject = subjectItem
        runner.i18n = fakeI18n
        runner.catalogs = { ru: { x: "ru" }, en: { x: "en" }, "ar-XB": { x: "ar" } }
        const mirroredCases = []
        runMatrix(["idle"], [0], function (entry) {
            const expected = entry.pair.direction === "rtl" ? rootHelper.width - startBox.width : 0
            compare(startBox.x, expected, entry.name)
            if (entry.pair.direction === "rtl")
                mirroredCases.push(entry.name)
        })
        compare(mirroredCases, ["idle/0/1x/en-rtl", "idle/0/1x/ar-XB-rtl"])
        verify(skipped.every(function (line) { return line.indexOf("scaleFactor") > 0 || line.indexOf("no catalog") > 0 }))
    }
}
