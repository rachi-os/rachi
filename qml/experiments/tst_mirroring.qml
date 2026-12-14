import QtQuick
import QtQuick.Layouts
import QtTest

// Experiment of 17.2 open question 1: what LayoutMirroring does to anchors, x, RowLayout, Text and Image.
// The assertions record the observed behaviour on the Qt of the development container (RESULTS.md, part 4).
// Pixels of the image are not observed: grabImage returns a white image on the offscreen platform (checked with a plain red
// Rectangle too), so only the properties are asserted; the drawn side of Image.mirror is left to the gallery snapshots.
TestCase {
    id: testCase
    name: "mirroring"
    when: windowShown
    width: 300
    height: 200

    Component {
        id: sceneComponent
        Item {
            id: scene
            property bool mirrored: false
            width: 200
            height: 100
            LayoutMirroring.enabled: mirrored
            LayoutMirroring.childrenInherit: true

            property alias anchored: anchoredBox
            property alias placed: placedBox
            property alias row: rowLayout
            property alias first: firstCell
            property alias last: lastCell
            property alias plain: plainText
            property alias forced: forcedText
            property alias arabic: arabicText
            property alias picture: image
            property alias mirrorPicture: mirrorImage

            Rectangle { id: anchoredBox; width: 20; height: 10; anchors.left: parent.left }
            Rectangle { id: placedBox; x: 10; width: 20; height: 10 }
            RowLayout {
                id: rowLayout
                y: 20
                width: parent.width
                Rectangle { id: firstCell; implicitWidth: 30; implicitHeight: 10 }
                Rectangle { id: lastCell; implicitWidth: 30; implicitHeight: 10 }
            }
            Text { id: plainText; y: 40; width: parent.width; text: "abc" }
            Text { id: forcedText; y: 50; width: parent.width; text: "abc"; horizontalAlignment: Text.AlignLeft }
            Text { id: arabicText; y: 55; width: parent.width; text: "\u0645\u0631\u062d\u0628\u0627" }
            Image { id: image; y: 60; width: 20; height: 10 }
            Image { id: mirrorImage; y: 70; x: 40; width: 20; height: 10; mirror: true }
        }
    }

    function scene(mirrored) {
        const created = createTemporaryObject(sceneComponent, testCase, { mirrored: mirrored })
        verify(created)
        return created
    }

    function test_mirroring_flips_anchors_not_x() {
        const plainScene = scene(false)
        compare(plainScene.anchored.x, 0)
        compare(plainScene.placed.x, 10)
        const mirroredScene = scene(true)
        compare(mirroredScene.anchored.x, mirroredScene.width - mirroredScene.anchored.width)
        compare(mirroredScene.placed.x, 10)
        verify(mirroredScene.anchored.LayoutMirroring.enabled)
    }

    function test_layouts_text_image_under_mirroring() {
        const plainScene = scene(false)
        const mirroredScene = scene(true)

        compare(plainScene.row.layoutDirection, Qt.LeftToRight)
        compare(mirroredScene.row.layoutDirection, Qt.LeftToRight)
        verify(plainScene.first.x < plainScene.last.x)
        verify(mirroredScene.first.x > mirroredScene.last.x)

        compare(plainScene.plain.horizontalAlignment, Text.AlignLeft)
        compare(mirroredScene.plain.horizontalAlignment, Text.AlignLeft)
        compare(plainScene.plain.effectiveHorizontalAlignment, Text.AlignLeft)
        compare(mirroredScene.plain.effectiveHorizontalAlignment, Text.AlignLeft)
        compare(mirroredScene.forced.effectiveHorizontalAlignment, Text.AlignRight)
        compare(plainScene.arabic.effectiveHorizontalAlignment, Text.AlignRight)
        compare(mirroredScene.arabic.effectiveHorizontalAlignment, Text.AlignRight)

        compare(plainScene.picture.mirror, false)
        compare(mirroredScene.picture.mirror, false)
        compare(mirroredScene.mirrorPicture.mirror, true)
        compare(mirroredScene.picture.LayoutMirroring.enabled, true)
    }
}
