import QtQuick
import Rachi.Ui

// What every module of the bar is drawn with: an optional icon and an optional text in one row. A module
// that has nothing to show (`shown` false) has no width, so `BarPanel` gives it no place (D-006). `source`
// is the object the module reads; `live` says whether it is one that answers: an object that calls itself
// available. A source that is absent, of another type or says it is not available hides its own module.
Item {
    id: entry

    property var source: null
    readonly property bool live: source !== null && typeof source === "object" && source.available === true
    property bool shown: live
    // Something else stands in the module's place for a while (an event on the face of the central island):
    // it has no width until then, and is what it was after.
    property bool covered: false
    property int barPriority: 0
    property string icon
    property string label
    property real textSize: Theme.type.size.body
    property real maxLabelWidth: 0
    // The colours by role; the bar gives its own set.
    property BarInks inks: BarInks {}
    property color ink: inks.secondary
    property int weight: Theme.type.weight.regular
    property string accessibleName

    implicitWidth: row.implicitWidth
    implicitHeight: row.implicitHeight
    width: shown && !covered ? implicitWidth : 0
    height: implicitHeight
    visible: shown && !covered

    Accessible.role: Accessible.StaticText
    Accessible.name: accessibleName

    Row {
        id: row
        spacing: Theme.space.xs

        Loader {
            active: entry.icon !== ""
            visible: active
            anchors.verticalCenter: parent.verticalCenter
            sourceComponent: Icon {
                name: entry.icon
                size: Icon.S
                color: entry.ink
            }
        }

        Text {
            visible: text !== ""
            anchors.verticalCenter: parent.verticalCenter
            width: entry.maxLabelWidth > 0 ? Math.min(implicitWidth, entry.maxLabelWidth) : implicitWidth
            text: entry.label
            elide: Text.ElideRight
            color: entry.ink
            font.family: Theme.type.family.sans
            font.pixelSize: entry.textSize
            // Before the theme is filled a weight is 0, which a font refuses with a warning.
            font.weight: Math.max(1, entry.weight)
            font.features: { "tnum": 1 }
        }
    }
}
