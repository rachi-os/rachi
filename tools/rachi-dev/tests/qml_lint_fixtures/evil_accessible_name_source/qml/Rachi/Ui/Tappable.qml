import QtQuick

Item {
    property string label
    Accessible.role: Accessible.Button
    Accessible.name: label

    MouseArea {
        anchors.fill: parent
    }
}
