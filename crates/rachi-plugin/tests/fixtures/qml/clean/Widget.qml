import QtQuick
import "format.js" as Format

Item {
    id: root

    property string label: ""

    implicitWidth: 24
    implicitHeight: 24

    Text {
        text: Format.shorten(root.label)
    }
}
