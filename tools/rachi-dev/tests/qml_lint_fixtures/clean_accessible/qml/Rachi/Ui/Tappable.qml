import QtQuick

Item {
    enum Requirement { Required, Optional, Unmarked }

    required property string accessibleName
    property int required: Tappable.Requirement.Optional

    Accessible.role: Accessible.Button
    Accessible.name: accessibleName
    activeFocusOnTab: true

    MouseArea {
        anchors.fill: parent
    }
}
